//! The bounded log of console lines shown in the Console panel.

use std::collections::VecDeque;

/// The number of lines kept before the oldest are dropped.
const MAX_LINES: usize = 2000;

/// Severity or origin of a console line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    /// Plain information.
    #[default]
    Info,
    /// A completed action.
    Success,
    /// Something that may need attention.
    Warning,
    /// A failure.
    Error,
    /// Output of the game or a build process.
    Game,
}

/// One line of console output with its level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogLine {
    /// The severity or origin.
    pub level: LogLevel,
    /// The text.
    pub text: String,
}

/// A bounded log of console lines.
#[derive(Clone, Debug, Default)]
pub struct ConsoleLog {
    /// The lines, oldest first.
    lines: VecDeque<LogLine>,
    /// Bytes of streamed output after the last newline.
    partial: Vec<u8>,
    /// Changes whenever the lines change.
    revision: u64,
    /// The number of error lines held.
    error_count: usize,
}

impl ConsoleLog {
    /// Appends a line, dropping the oldest ones beyond the limit.
    pub fn add(&mut self, level: LogLevel, text: impl Into<String>) {
        self.lines.push_back(LogLine {
            level,
            text: text.into(),
        });
        if level == LogLevel::Error {
            self.error_count += 1;
        }
        while self.lines.len() > MAX_LINES {
            if let Some(dropped) = self.lines.pop_front()
                && dropped.level == LogLevel::Error
            {
                self.error_count = self.error_count.saturating_sub(1);
            }
        }
        self.revision += 1;
    }

    /// Appends an info line.
    pub fn info(&mut self, text: impl Into<String>) {
        self.add(LogLevel::Info, text);
    }

    /// Appends a success line.
    pub fn success(&mut self, text: impl Into<String>) {
        self.add(LogLevel::Success, text);
    }

    /// Appends a warning line.
    pub fn warning(&mut self, text: impl Into<String>) {
        self.add(LogLevel::Warning, text);
    }

    /// Appends an error line.
    pub fn error(&mut self, text: impl Into<String>) {
        self.add(LogLevel::Error, text);
    }

    /// Appends streamed output, emitting a line per newline and holding back
    /// any trailing partial line; carriage returns are dropped.
    pub fn append_stream(&mut self, level: LogLevel, chunk: &str) {
        self.append_stream_bytes(level, chunk.as_bytes());
    }

    /// Appends streamed output given as bytes, which may split a multi-byte
    /// character between chunks; invalid UTF-8 becomes replacement characters.
    pub fn append_stream_bytes(&mut self, level: LogLevel, chunk: &[u8]) {
        for &byte in chunk {
            match byte {
                b'\r' => {}
                b'\n' => {
                    let line = std::mem::take(&mut self.partial);
                    self.add(level, String::from_utf8_lossy(&line).into_owned());
                }
                _ => self.partial.push(byte),
            }
        }
    }

    /// Removes all lines.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.partial.clear();
        self.error_count = 0;
        self.revision += 1;
    }

    /// The lines, oldest first.
    pub const fn lines(&self) -> &VecDeque<LogLine> {
        &self.lines
    }

    /// A counter that changes whenever the lines change.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// The number of error lines currently held.
    pub const fn error_count(&self) -> usize {
        self.error_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Levels, counts and the revision follow what was added.
    #[test]
    fn lines_carry_levels_and_count_errors() {
        let mut log = ConsoleLog::default();
        assert!(log.lines().is_empty());
        assert_eq!(log.error_count(), 0);

        log.info("hello");
        log.warning("careful");
        log.error("broken");
        assert_eq!(log.lines().len(), 3);
        assert_eq!(log.error_count(), 1);
        assert_eq!(log.lines()[0].level, LogLevel::Info);
        assert_eq!(log.lines()[2].level, LogLevel::Error);

        log.success("done");
        assert_eq!(
            log.lines().back().map(|line| line.level),
            Some(LogLevel::Success)
        );
    }

    /// Streamed output becomes lines at newlines and holds back a partial line.
    #[test]
    fn streams_split_into_lines() {
        let mut log = ConsoleLog::default();
        let before = log.revision();
        log.append_stream(LogLevel::Game, "one\r\ntwo\n");
        assert_eq!(log.lines().len(), 2);
        assert_eq!(log.lines()[0].text, "one");
        assert_eq!(log.lines()[1].text, "two");
        assert!(log.revision() > before);

        log.append_stream(LogLevel::Game, "partial");
        assert_eq!(log.lines().len(), 2);
        log.append_stream(LogLevel::Game, " line\n");
        assert_eq!(log.lines().len(), 3);
        assert_eq!(log.lines()[2].text, "partial line");
        assert_eq!(log.lines()[2].level, LogLevel::Game);
    }

    /// A character split across two chunks survives.
    #[test]
    fn streams_join_split_characters() {
        let mut log = ConsoleLog::default();
        let bytes = "grön\n".as_bytes();
        log.append_stream_bytes(LogLevel::Game, &bytes[..3]);
        log.append_stream_bytes(LogLevel::Game, &bytes[3..]);
        assert_eq!(log.lines()[0].text, "grön");
    }

    /// Clearing empties the log and the error count; the log stays bounded.
    #[test]
    fn clear_and_limit() {
        let mut log = ConsoleLog::default();
        log.error("broken");
        log.clear();
        assert!(log.lines().is_empty());
        assert_eq!(log.error_count(), 0);

        log.error("first");
        for _ in 0..2500 {
            log.info("line");
        }
        assert!(log.lines().len() <= MAX_LINES);
        assert_eq!(log.error_count(), 0);
    }
}
