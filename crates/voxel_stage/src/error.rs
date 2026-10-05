//! The failure of a stage operation, carried as the message the C++ engine's
//! exception would have held.

use std::fmt;

/// Why a stage operation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageError {
    /// The description.
    message: String,
}

impl StageError {
    /// Creates an error from its description.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The description.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for StageError {
    /// Writes the description.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for StageError {}

impl From<voxel_scene::Error> for StageError {
    /// Takes the message of an entity world refusal.
    fn from(error: voxel_scene::Error) -> Self {
        Self::new(error.message())
    }
}

impl From<String> for StageError {
    /// Wraps a description.
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

impl From<&str> for StageError {
    /// Wraps a description.
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}
