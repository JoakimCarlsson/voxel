//! The profile capture shown in the Profiler panel, either followed live from a
//! running game or loaded from a file.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use voxel_diagnostic::Capture;
use voxel_diagnostic::capture::Reader;

/// Frames kept while following a live capture.
pub const LIVE_FRAME_LIMIT: usize = 3600;

/// The profile capture of the editor, followed or loaded.
pub struct ProfileFeed {
    /// Parses the capture bytes.
    reader: Reader,
    /// The followed or loaded file.
    path: PathBuf,
    /// Why the last load failed, empty when it did not.
    load_error: String,
    /// How many bytes of the followed file have been read.
    offset: u64,
    /// Changes whenever the capture changes.
    revision: u64,
    /// Whether a live capture is being followed.
    following: bool,
}

impl Default for ProfileFeed {
    /// An empty feed.
    fn default() -> Self {
        Self {
            reader: Reader::new(LIVE_FRAME_LIMIT, false),
            path: PathBuf::new(),
            load_error: String::new(),
            offset: 0,
            revision: 0,
            following: false,
        }
    }
}

/// Reads a file from a byte offset to its end.
fn read_from(path: &Path, offset: u64) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

impl ProfileFeed {
    /// Creates an empty feed.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts following a capture file the game is about to write, discarding
    /// any previous file and data.
    pub fn follow(&mut self, path: &Path) {
        let _ = std::fs::remove_file(path);
        self.reader = Reader::new(LIVE_FRAME_LIMIT, false);
        self.load_error.clear();
        self.path = path.to_path_buf();
        self.offset = 0;
        self.following = true;
        self.revision += 1;
    }

    /// Loads a complete capture file, replacing the current data; a failure is
    /// kept in [`Self::error`].
    pub fn load(&mut self, path: &Path) {
        self.following = false;
        self.path = path.to_path_buf();
        self.offset = 0;
        self.load_error.clear();
        self.reader = Reader::new(0, false);
        match read_from(path, 0) {
            Ok(bytes) => self.reader.feed(&bytes),
            Err(problem) => self.load_error = problem,
        }
        if self.load_error.is_empty() && !self.reader.has_header() && self.reader.error().is_empty()
        {
            self.load_error = format!("{} is not a voxel profile capture", path.display());
        }
        self.revision += 1;
    }

    /// Stops reading appended data while keeping what was read.
    pub const fn stop_following(&mut self) {
        self.following = false;
    }

    /// Discards the captured data; a loaded file's path is forgotten too.
    pub fn clear(&mut self) {
        self.reader = Reader::new(if self.following { LIVE_FRAME_LIMIT } else { 0 }, false);
        self.load_error.clear();
        if !self.following {
            self.path = PathBuf::new();
        }
        self.revision += 1;
    }

    /// Reads data appended to the followed file since the last call.
    pub fn poll(&mut self) {
        if self.following {
            self.read_appended();
        }
    }

    /// Feeds the reader with the bytes appended to the file, restarting when the
    /// file shrank, and bumps the revision when frames changed.
    fn read_appended(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        let Ok(size) = std::fs::metadata(&self.path).map(|metadata| metadata.len()) else {
            return;
        };
        if size < self.offset {
            self.reader = Reader::new(LIVE_FRAME_LIMIT, false);
            self.offset = 0;
        }
        if size == self.offset {
            return;
        }
        let Ok(bytes) = read_from(&self.path, self.offset) else {
            return;
        };
        self.offset += bytes.len() as u64;
        let before = self.reader.capture().frames.len();
        let last_index = self
            .reader
            .capture()
            .frames
            .back()
            .map_or(0, |frame| frame.index);
        self.reader.feed(&bytes);
        let capture = self.reader.capture();
        let changed = capture.frames.len() != before
            || capture
                .frames
                .back()
                .is_some_and(|frame| frame.index != last_index);
        if changed {
            self.revision += 1;
        }
    }

    /// The capture read so far.
    pub const fn capture(&self) -> &Capture {
        self.reader.capture()
    }

    /// The load error, or else the reader's parse error; empty when none.
    pub fn error(&self) -> &str {
        if self.load_error.is_empty() {
            self.reader.error()
        } else {
            &self.load_error
        }
    }

    /// The followed or loaded file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether a live capture is being followed.
    pub const fn following(&self) -> bool {
        self.following
    }

    /// A counter that changes whenever the capture changes.
    pub const fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::testing::ScratchDirectory;

    /// The header line of a capture.
    fn header() -> String {
        let format = voxel_diagnostic::recorder::CAPTURE_FORMAT;
        let version = voxel_diagnostic::recorder::CAPTURE_VERSION;
        format!("{{\"format\":\"{format}\",\"version\":{version}}}\n")
    }

    /// One frame line with no zones.
    fn frame(index: u64) -> String {
        format!(
            "{{\"frame\":{index},\"begin\":0,\"ms\":1,\"cpu\":[],\"gpu\":[],\"workers\":[],\"counters\":[]}}\n"
        )
    }

    /// Following a file picks up frames as they are appended.
    #[test]
    fn follows_an_appended_file() {
        let directory = ScratchDirectory::new("feed-follow");
        let path = directory.path().join("play.vprof");
        let mut feed = ProfileFeed::new();
        feed.follow(&path);
        assert!(feed.following());
        feed.poll();
        assert!(feed.capture().frames.is_empty());

        let mut file = std::fs::File::create(&path).expect("create capture");
        file.write_all(header().as_bytes()).expect("write header");
        file.write_all(frame(1).as_bytes()).expect("write frame");
        file.flush().expect("flush");
        let before = feed.revision();
        feed.poll();
        assert_eq!(feed.capture().frames.len(), 1);
        assert!(feed.revision() > before);

        file.write_all(frame(2).as_bytes()).expect("write frame");
        file.flush().expect("flush");
        feed.poll();
        assert_eq!(feed.capture().frames.len(), 2);

        feed.stop_following();
        file.write_all(frame(3).as_bytes()).expect("write frame");
        file.flush().expect("flush");
        feed.poll();
        assert_eq!(feed.capture().frames.len(), 2);
    }

    /// Loading reports a missing file and a file that is not a capture.
    #[test]
    fn load_reports_failures() {
        let directory = ScratchDirectory::new("feed-load");
        let mut feed = ProfileFeed::new();
        feed.load(&directory.path().join("absent.vprof"));
        assert!(!feed.error().is_empty());

        let other = directory.path().join("other.vprof");
        std::fs::write(&other, "hello\n").expect("write file");
        feed.load(&other);
        assert!(!feed.error().is_empty());
        assert!(!feed.following());

        let good = directory.path().join("good.vprof");
        std::fs::write(&good, format!("{}{}", header(), frame(7))).expect("write file");
        feed.load(&good);
        assert!(feed.error().is_empty());
        assert_eq!(feed.capture().frames.len(), 1);
        feed.clear();
        assert!(feed.capture().frames.is_empty());
        assert!(feed.path().as_os_str().is_empty());
    }
}
