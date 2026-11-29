//! A byte range of a file read as if it were a file of its own, which is how
//! audio packed inside an archive is streamed without unpacking it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// A byte range of an open file. Reads end at the end of the range and seeks
/// are relative to its start.
#[derive(Debug)]
pub struct FileSpan {
    /// The open file.
    file: File,
    /// Where the range starts in the file.
    start: u64,
    /// The bytes in the range.
    length: u64,
    /// The read position, from the start of the range.
    position: u64,
}

impl FileSpan {
    /// Opens the range of `length` bytes at `start` in a file.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened or positioned.
    pub fn open(path: &Path, start: u64, length: u64) -> io::Result<Self> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(start))?;
        Ok(Self {
            file,
            start,
            length,
            position: 0,
        })
    }

    /// Opens a whole file as one range.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened or its size cannot be read.
    pub fn whole(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Ok(Self {
            file,
            start: 0,
            length,
            position: 0,
        })
    }

    /// The bytes in the range.
    pub const fn byte_len(&self) -> u64 {
        self.length
    }
}

impl Read for FileSpan {
    /// Reads up to the end of the range.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let remaining = self.length.saturating_sub(self.position);
        let wanted = usize::try_from(remaining).map_or(buffer.len(), |left| left.min(buffer.len()));
        let Some(target) = buffer.get_mut(..wanted) else {
            return Ok(0);
        };
        let count = self.file.read(target)?;
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for FileSpan {
    /// Moves the read position within the range; a position before its start
    /// is an error and one past its end reads nothing.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let wanted = match target {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.length.checked_add_signed(offset),
        };
        let position = wanted.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before the start of the range",
            )
        })?;
        self.file.seek(SeekFrom::Start(self.start + position))?;
        self.position = position;
        Ok(position)
    }
}
