//! The asset pack: one file holding the assets of a published game, and the
//! mount that lets the file readers of this crate find assets inside it.
//!
//! A pack is a header, an index of paths with the byte range of each, and the
//! files end to end, uncompressed, so an asset is read or streamed straight
//! from its range. A game mounts at most one pack. The pack file then stands
//! for a directory: a path below it names the packed file of that relative
//! path, and [`read_file`], [`locate_file`] and [`file_exists`] answer for it
//! as they do for a file on disk.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

/// The bytes every pack starts with.
const MAGIC: [u8; 8] = *b"VOXELPAK";

/// The version written to every pack, and the only one read.
pub const PACK_FORMAT_VERSION: u32 = 1;

/// The bytes before the index: the magic, the version and the entry count.
const HEADER_SIZE: u64 = 16;

/// The bytes of an index entry beside its path: the path length, the offset
/// and the length.
const ENTRY_OVERHEAD: u64 = 18;

/// A file to put in a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    /// The path the file has in the pack, with forward slashes.
    pub relative: String,
    /// The file on disk.
    pub source: PathBuf,
}

/// Where the bytes of a file are: a whole file on disk, or a range of a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRange {
    /// The file on disk that holds the bytes.
    pub file: PathBuf,
    /// Where the bytes start in it.
    pub start: u64,
    /// How many bytes there are.
    pub length: u64,
}

/// One packed file.
#[derive(Debug)]
struct PackEntry {
    /// The path in the pack, with forward slashes.
    path: String,
    /// Where its bytes start in the pack.
    offset: u64,
    /// How many bytes it has.
    length: u64,
}

/// The index of a pack on disk.
#[derive(Debug)]
struct Pack {
    /// The pack file, which is also the directory its entries appear under.
    file: PathBuf,
    /// The entries, sorted by path.
    entries: Vec<PackEntry>,
}

/// The pack the process reads assets from, once one is mounted.
static MOUNTED: OnceLock<Pack> = OnceLock::new();

/// The message for a file that cannot be read.
fn unreadable(path: &Path) -> String {
    format!("could not open {}", path.display())
}

/// Writes a pack holding the given files and returns its size in bytes.
///
/// # Errors
///
/// When two files share a path, a path is too long, a file cannot be read or
/// changes size while it is packed, or the pack cannot be written.
pub fn write_pack(destination: &Path, files: &[PackFile]) -> Result<u64, String> {
    let mut sized = Vec::with_capacity(files.len());
    for file in files {
        let length = fs::metadata(&file.source)
            .map_err(|_| unreadable(&file.source))?
            .len();
        let path_length = u16::try_from(file.relative.len())
            .map_err(|_| format!("the path {} is too long to pack", file.relative))?;
        sized.push((file, path_length, length));
    }
    sized.sort_by(|a, b| a.0.relative.cmp(&b.0.relative));
    if let Some(pair) = sized
        .windows(2)
        .find(|pair| pair[0].0.relative == pair[1].0.relative)
    {
        return Err(format!("{} is packed twice", pair[0].0.relative));
    }
    let count = u32::try_from(sized.len()).map_err(|_| "too many files to pack".to_owned())?;
    let index_size: u64 = sized
        .iter()
        .map(|(_, path_length, _)| ENTRY_OVERHEAD + u64::from(*path_length))
        .sum();
    let failed =
        |problem: io::Error| format!("could not write {}: {problem}", destination.display());
    let mut writer = BufWriter::new(File::create(destination).map_err(failed)?);
    writer.write_all(&MAGIC).map_err(failed)?;
    writer
        .write_all(&PACK_FORMAT_VERSION.to_le_bytes())
        .map_err(failed)?;
    writer.write_all(&count.to_le_bytes()).map_err(failed)?;
    let mut offset = HEADER_SIZE + index_size;
    for (file, path_length, length) in &sized {
        writer
            .write_all(&path_length.to_le_bytes())
            .map_err(failed)?;
        writer.write_all(file.relative.as_bytes()).map_err(failed)?;
        writer.write_all(&offset.to_le_bytes()).map_err(failed)?;
        writer.write_all(&length.to_le_bytes()).map_err(failed)?;
        offset += length;
    }
    for (file, _, length) in &sized {
        let source = File::open(&file.source).map_err(|_| unreadable(&file.source))?;
        let copied = io::copy(&mut source.take(*length), &mut writer).map_err(failed)?;
        if copied != *length {
            return Err(format!(
                "{} changed while it was packed",
                file.source.display()
            ));
        }
    }
    writer.flush().map_err(failed)?;
    Ok(offset)
}

/// Reads a fixed number of bytes.
fn read_array<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0_u8; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Reads the entries of a pack's index, checking each against the pack's size.
fn read_entries(reader: &mut impl Read, count: u32, size: u64) -> Option<Vec<PackEntry>> {
    let mut entries = Vec::new();
    for _ in 0..count {
        let path_length = u16::from_le_bytes(read_array(reader).ok()?);
        let mut path = vec![0_u8; usize::from(path_length)];
        reader.read_exact(&mut path).ok()?;
        let offset = u64::from_le_bytes(read_array(reader).ok()?);
        let length = u64::from_le_bytes(read_array(reader).ok()?);
        if offset.checked_add(length)? > size {
            return None;
        }
        entries.push(PackEntry {
            path: String::from_utf8(path).ok()?,
            offset,
            length,
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Some(entries)
}

/// Reads the index of a pack.
///
/// # Errors
///
/// When the file cannot be read, is not a pack, has another version or its
/// index is damaged.
fn read_pack(path: &Path) -> Result<Pack, String> {
    let file = File::open(path).map_err(|_| unreadable(path))?;
    let size = file.metadata().map_err(|_| unreadable(path))?.len();
    let mut reader = BufReader::new(file);
    let not_a_pack = || format!("{} is not an asset pack", path.display());
    if read_array::<8>(&mut reader).map_err(|_| not_a_pack())? != MAGIC {
        return Err(not_a_pack());
    }
    let version = u32::from_le_bytes(read_array(&mut reader).map_err(|_| not_a_pack())?);
    if version != PACK_FORMAT_VERSION {
        return Err(format!(
            "{} is asset pack version {version}; this build reads version {PACK_FORMAT_VERSION}",
            path.display()
        ));
    }
    let count = u32::from_le_bytes(read_array(&mut reader).map_err(|_| not_a_pack())?);
    let entries = read_entries(&mut reader, count, size)
        .ok_or_else(|| format!("the index of {} is damaged", path.display()))?;
    Ok(Pack {
        file: path.to_path_buf(),
        entries,
    })
}

/// Mounts a pack for the rest of the process: every path below the pack file
/// then names the packed file of that relative path.
///
/// # Errors
///
/// When the pack cannot be read, has another version, or a pack is already
/// mounted.
pub fn mount_pack(path: &Path) -> Result<(), String> {
    let pack = read_pack(path)?;
    MOUNTED
        .set(pack)
        .map_err(|_| "an asset pack is already mounted".to_owned())
}

/// The mounted pack and the path inside it that a file system path names;
/// `None` when no pack is mounted or the path is not below it.
fn packed_path(path: &Path) -> Option<(&'static Pack, String)> {
    let pack = MOUNTED.get()?;
    let inside = path.strip_prefix(&pack.file).ok()?;
    let mut relative = String::new();
    for part in inside.components() {
        if part == Component::CurDir {
            continue;
        }
        if !relative.is_empty() {
            relative.push('/');
        }
        relative.push_str(&part.as_os_str().to_string_lossy());
    }
    Some((pack, relative))
}

impl Pack {
    /// The entry of a path in the pack.
    fn entry(&self, relative: &str) -> Option<&PackEntry> {
        self.entries
            .binary_search_by(|entry| entry.path.as_str().cmp(relative))
            .ok()
            .and_then(|index| self.entries.get(index))
    }

    /// Reads the bytes of an entry.
    fn read(&self, entry: &PackEntry) -> io::Result<Vec<u8>> {
        let length = usize::try_from(entry.length)
            .map_err(|_| io::Error::new(io::ErrorKind::OutOfMemory, "the file is too large"))?;
        let mut file = File::open(&self.file)?;
        file.seek(SeekFrom::Start(entry.offset))?;
        let mut bytes = vec![0_u8; length];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

/// Where the bytes of a file are: the file itself, or its range in the
/// mounted pack when the path lies below it.
///
/// # Errors
///
/// When there is no such file.
pub fn locate_file(path: &Path) -> Result<FileRange, String> {
    if let Some((pack, relative)) = packed_path(path) {
        let entry = pack.entry(&relative).ok_or_else(|| unreadable(path))?;
        return Ok(FileRange {
            file: pack.file.clone(),
            start: entry.offset,
            length: entry.length,
        });
    }
    let length = fs::metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .ok_or_else(|| unreadable(path))?
        .len();
    Ok(FileRange {
        file: path.to_path_buf(),
        start: 0,
        length,
    })
}

/// Reads a whole file, from the mounted pack when the path lies below it.
///
/// # Errors
///
/// When the file cannot be read.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    match packed_path(path) {
        Some((pack, relative)) => pack
            .entry(&relative)
            .and_then(|entry| pack.read(entry).ok())
            .ok_or_else(|| unreadable(path)),
        None => fs::read(path).map_err(|_| unreadable(path)),
    }
}

/// Whether a path names something: an entry of the mounted pack when the path
/// lies below it, and anything on disk otherwise.
pub fn file_exists(path: &Path) -> bool {
    match packed_path(path) {
        Some((pack, relative)) => pack.entry(&relative).is_some(),
        None => path.exists(),
    }
}

/// The files of the mounted pack below a directory, relative to it and in
/// path order; `None` when the directory is not the mounted pack or inside it.
pub(crate) fn packed_files(root: &Path) -> Option<Vec<String>> {
    let (pack, prefix) = packed_path(root)?;
    Some(
        pack.entries
            .iter()
            .filter_map(|entry| {
                if prefix.is_empty() {
                    Some(entry.path.clone())
                } else {
                    entry
                        .path
                        .strip_prefix(&prefix)
                        .and_then(|rest| rest.strip_prefix('/'))
                        .map(str::to_owned)
                }
            })
            .collect(),
    )
}
