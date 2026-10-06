//! The failure of an engine operation or of a callback into game code.

use std::fmt;

use voxel_stage::StageError;

/// Why an engine operation or a game callback failed, as a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineError {
    /// The description.
    message: String,
}

impl EngineError {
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

impl fmt::Display for EngineError {
    /// Writes the description.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for EngineError {}

impl From<StageError> for EngineError {
    /// Takes the message of a scene refusal.
    fn from(error: StageError) -> Self {
        Self::new(error.message())
    }
}

impl From<String> for EngineError {
    /// Wraps a description.
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

impl From<&str> for EngineError {
    /// Wraps a description.
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

/// What a callback into game code or an engine call answers.
pub type EngineResult<T = ()> = Result<T, EngineError>;
