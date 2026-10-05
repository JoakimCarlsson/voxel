//! The failure of an audio operation, carrying the message the C++ side throws.

use std::fmt;

/// An audio operation that failed: a file that cannot be read or decoded, or a
/// resource that cannot be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The description shown to the user.
    message: String,
}

impl Error {
    /// Creates an error with a description.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The description of the failure.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    /// Writes the description.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
