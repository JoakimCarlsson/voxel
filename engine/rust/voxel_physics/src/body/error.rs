//! Errors reported by body operations that throw in the C++ engine.

use std::fmt;

/// A body operation that was given an argument outside its domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A shape index at or beyond the number of shapes of the body.
    ShapeIndexOutOfRange,
    /// A mass override that is not greater than zero, which includes NaN.
    MassNotPositive,
}

impl fmt::Display for Error {
    /// Writes the message of the C++ exception the error replaces.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShapeIndexOutOfRange => formatter.write_str("Shape index is outside the body"),
            Self::MassNotPositive => formatter.write_str("Rigid body mass must be positive"),
        }
    }
}

impl std::error::Error for Error {}
