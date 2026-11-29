//! Reading and atomically replacing the files of a project, and the metadata
//! sidecar that gives every asset its identity.

use std::fs;
use std::path::{Path, PathBuf};

use crate::guid::Guid;
use crate::json::{self, Value};
use crate::pack::{file_exists, packed_files, read_file};

/// Version written to every metadata sidecar.
const META_FORMAT_VERSION: f64 = 1.0;
/// Extension appended to an asset path to name its metadata sidecar.
const META_EXTENSION: &str = ".meta";
/// Extension of the move journal records.
const JOURNAL_EXTENSION: &str = "move";

/// How audio is loaded, as a sidecar stores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum AudioPolicy {
    /// Chosen from the clip's size.
    #[default]
    Automatic = 0,
    /// Decoded fully on load.
    Decompressed = 1,
    /// Decoded while playing.
    Stream = 2,
}

impl AudioPolicy {
    /// The serialised key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Decompressed => "decompressed",
            Self::Stream => "stream",
        }
    }

    /// The policy a key names; automatic for an unknown key.
    pub fn from_key(key: &str) -> Self {
        match key {
            "decompressed" => Self::Decompressed,
            "stream" => Self::Stream,
            _ => Self::Automatic,
        }
    }

    /// The policy a wire code names.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Automatic),
            1 => Some(Self::Decompressed),
            2 => Some(Self::Stream),
            _ => None,
        }
    }
}

/// The contents of a metadata sidecar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AssetMeta {
    /// The asset identity.
    pub id: Guid,
    /// How audio assets are loaded.
    pub audio_policy: AudioPolicy,
}

/// An asset found by a scan: its identity and path relative to the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedAsset {
    /// The asset identity.
    pub id: Guid,
    /// The path relative to the scanned root, with forward slashes.
    pub relative: String,
}

/// What a scan of a project's assets found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetScan {
    /// The first path of every identity, in scan order.
    pub entries: Vec<IndexedAsset>,
    /// One message for every identity found at a second path.
    pub duplicates: Vec<String>,
}

/// The system's description of a failure, without the numeric suffix Rust adds.
pub fn describe_io_error(problem: &std::io::Error) -> String {
    let text = problem.to_string();
    match text.rfind(" (os error ") {
        Some(position) => text.get(..position).unwrap_or(&text).to_owned(),
        None => text,
    }
}

/// Reads a whole file as UTF-8 text, from the mounted asset pack when the path
/// lies below it.
pub fn read_text_file(path: &Path) -> Result<String, String> {
    let bytes = read_file(path)?;
    String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8", path.display()))
}

/// Creates the parent directory of a path when it is missing.
fn create_parent(path: &Path) -> Result<(), String> {
    let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        return Ok(());
    };
    if fs::create_dir_all(parent).is_err() && !parent.is_dir() {
        return Err(format!("could not create directory {}", parent.display()));
    }
    Ok(())
}

/// Writes a file, creating its directory and truncating an existing file.
pub fn write_file(path: &Path, content: &[u8]) -> Result<(), String> {
    create_parent(path)?;
    fs::write(path, content).map_err(|_| format!("could not write {}", path.display()))
}

/// A temporary name beside a file, unique to this call.
fn temporary_beside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let suffix = Guid::generate().low;
    path.with_file_name(format!("{name}.{suffix:x}.tmp"))
}

/// Replaces a file by writing a temporary beside it and renaming it into place,
/// keeping the previous contents in the backup directory when one is given.
pub fn replace_file(
    path: &Path,
    content: &[u8],
    backup_directory: Option<&Path>,
) -> Result<(), String> {
    create_parent(path)?;
    let temporary = temporary_beside(path);
    write_file(&temporary, content)?;
    if let Some(directory) = backup_directory
        && path.exists()
    {
        let _ = fs::create_dir_all(directory);
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let _ = fs::copy(path, directory.join(format!("{name}.previous")));
    }
    match fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(problem) => {
            let _ = fs::remove_file(&temporary);
            Err(format!(
                "could not replace {}: {}",
                path.display(),
                describe_io_error(&problem)
            ))
        }
    }
}

/// The path of the metadata sidecar of an asset.
pub fn meta_path(asset: &Path) -> PathBuf {
    let mut name = asset.as_os_str().to_owned();
    name.push(META_EXTENSION);
    PathBuf::from(name)
}

/// Reads the sidecar of an asset; `None` when there is none.
pub fn load_asset_meta(asset: &Path) -> Result<Option<AssetMeta>, String> {
    let path = meta_path(asset);
    if !file_exists(&path) {
        return Ok(None);
    }
    let document = json::parse(&read_text_file(&path)?)?;
    let id = Guid::from_text(document.string_or_empty("id"))
        .ok_or_else(|| format!("asset metadata {} has no usable identifier", path.display()))?;
    Ok(Some(AssetMeta {
        id,
        audio_policy: AudioPolicy::from_key(document.string_or("audio_policy", "automatic")),
    }))
}

/// Writes the sidecar of an asset; the audio policy only for audio assets.
pub fn save_asset_meta(asset: &Path, meta: &AssetMeta, is_audio: bool) -> Result<(), String> {
    let mut document = Value::object();
    document.set("format_version", Value::Number(META_FORMAT_VERSION));
    document.set("id", Value::text(meta.id.to_text()));
    if is_audio {
        document.set("audio_policy", Value::text(meta.audio_policy.key()));
    }
    replace_file(&meta_path(asset), json::write(&document).as_bytes(), None)
}

/// Reads the sidecar of an asset, writing a new one when there is none.
pub fn ensure_asset_meta(asset: &Path, is_audio: bool) -> Result<AssetMeta, String> {
    if let Some(existing) = load_asset_meta(asset)? {
        return Ok(existing);
    }
    let meta = AssetMeta {
        id: Guid::generate(),
        audio_policy: AudioPolicy::Automatic,
    };
    save_asset_meta(asset, &meta, is_audio)?;
    Ok(meta)
}

/// Whether a file name has one of the extensions, compared in lower case.
fn has_extension(path: &Path, extensions: &[String]) -> bool {
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy().to_ascii_lowercase()));
    extension.is_some_and(|extension| extensions.contains(&extension))
}

/// The path relative to a root with forward slashes; empty when it is not under it.
fn relative_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).map_or_else(
        |_| String::new(),
        |relative| {
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        },
    )
}

/// Adds an asset to a scan; a repeated identity at another path is a duplicate.
fn add_to_scan(scan: &mut AssetScan, id: Guid, relative: String) {
    if !id.valid() {
        return;
    }
    if let Some(entry) = scan.entries.iter().find(|entry| entry.id == id) {
        if entry.relative != relative {
            scan.duplicates.push(format!(
                "{} is used by {} and {relative}",
                id.to_text(),
                entry.relative
            ));
        }
        return;
    }
    scan.entries.push(IndexedAsset { id, relative });
}

/// Walks a directory, skipping hidden entries, and adds every asset that has a
/// readable sidecar.
fn scan_directory(root: &Path, directory: &Path, extensions: &[String], scan: &mut AssetScan) {
    let Ok(listing) = fs::read_dir(directory) else {
        return;
    };
    for entry in listing.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            scan_directory(root, &path, extensions, scan);
        } else if kind.is_file()
            && has_extension(&path, extensions)
            && let Ok(Some(meta)) = load_asset_meta(&path)
        {
            add_to_scan(scan, meta.id, relative_of(root, &path));
        }
    }
}

/// Scans a project root for assets with the given lower case extensions. A root
/// that is the mounted asset pack lists the pack's assets.
pub fn scan_assets(root: &Path, extensions: &[String]) -> AssetScan {
    let mut scan = AssetScan::default();
    if let Some(files) = packed_files(root) {
        for relative in files {
            if has_extension(Path::new(&relative), extensions)
                && let Ok(Some(meta)) = load_asset_meta(&root.join(&relative))
            {
                add_to_scan(&mut scan, meta.id, relative);
            }
        }
        return scan;
    }
    if root.as_os_str().is_empty() || !root.is_dir() {
        return scan;
    }
    scan_directory(root, root, extensions, &mut scan);
    scan
}

/// Moves an asset and its sidecar, journaling the move so a crash can be
/// recovered from.
pub fn move_asset(from: &Path, to: &Path, journal_directory: Option<&Path>) -> Result<(), String> {
    if !from.exists() {
        return Err(format!("no such asset {}", from.display()));
    }
    if to.exists() {
        return Err(format!("{} already exists", to.display()));
    }
    let mut journal = None;
    if let Some(directory) = journal_directory {
        let _ = fs::create_dir_all(directory);
        let name = from
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let record_path = directory.join(format!("{name}.{JOURNAL_EXTENSION}"));
        let mut record = Value::object();
        record.set("from", Value::text(from.to_string_lossy()));
        record.set("to", Value::text(to.to_string_lossy()));
        write_file(&record_path, json::write(&record).as_bytes())?;
        journal = Some(record_path);
    }
    let discard = |journal: &Option<PathBuf>| {
        if let Some(path) = journal {
            let _ = fs::remove_file(path);
        }
    };
    if let Err(problem) = fs::rename(from, to) {
        discard(&journal);
        return Err(format!(
            "could not move {}: {}",
            from.display(),
            describe_io_error(&problem)
        ));
    }
    let meta_from = meta_path(from);
    if meta_from.exists()
        && let Err(problem) = fs::rename(&meta_from, meta_path(to))
    {
        return Err(format!(
            "moved {} but could not move its metadata: {}",
            from.display(),
            describe_io_error(&problem)
        ));
    }
    discard(&journal);
    Ok(())
}

/// Copies an asset and gives the copy a new identity.
pub fn duplicate_asset(from: &Path, to: &Path, is_audio: bool) -> Result<Guid, String> {
    fs::copy(from, to)
        .map_err(|problem| format!("could not copy {}: {problem}", from.display()))?;
    let meta = AssetMeta {
        id: Guid::generate(),
        audio_policy: AudioPolicy::Automatic,
    };
    save_asset_meta(to, &meta, is_audio)?;
    Ok(meta.id)
}

/// Finishes the sidecar moves a crash interrupted and removes their journals.
pub fn recover_asset_moves(journal_directory: &Path) {
    let Ok(listing) = fs::read_dir(journal_directory) else {
        return;
    };
    for entry in listing.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|extension| extension != JOURNAL_EXTENSION)
        {
            continue;
        }
        let record = read_text_file(&path).and_then(|text| json::parse(&text));
        if let Ok(record) = record {
            let from = PathBuf::from(record.string_or_empty("from"));
            let to = PathBuf::from(record.string_or_empty("to"));
            let meta_from = meta_path(&from);
            if to.exists() && meta_from.exists() {
                let _ = fs::rename(&meta_from, meta_path(&to));
            }
        }
        let _ = fs::remove_file(&path);
    }
}
