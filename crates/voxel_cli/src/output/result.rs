//! What a command returns: a shaped value with its events, or a failure, and the
//! exit codes a failure maps to.

use super::value::Value;

/// The process exit codes of the voxel command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitCode {
    /// Success.
    Success = 0,
    /// General error.
    General = 1,
    /// Usage error.
    Usage = 2,
    /// No project, or the path is not a project.
    NoProject = 3,
    /// Document rejected: version mismatch, a stale schema, or a changed file.
    Document = 4,
    /// Validation failed.
    Validation = 5,
    /// Operation failed: build, save, launch.
    Operation = 6,
    /// No running editor to attach to, or it refused.
    NoSession = 7,
    /// Tests ran and failed.
    TestsFailed = 8,
    /// The project is locked by another live `voxel`.
    Locked = 9,
    /// Interrupted.
    Interrupted = 130,
    /// Terminated.
    Terminated = 143,
}

impl ExitCode {
    /// The number the process exits with.
    pub const fn number(self) -> i32 {
        self as i32
    }

    /// The human-readable meaning of the code.
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::General => "general error",
            Self::Usage => "usage error",
            Self::NoProject => "no project, or the path is not a project",
            Self::Document => "document rejected",
            Self::Validation => "validation failed",
            Self::Operation => "operation failed",
            Self::NoSession => "no running editor to attach to, or it refused",
            Self::TestsFailed => "tests ran and failed",
            Self::Locked => "the project is locked by another voxel that is still alive",
            Self::Interrupted => "interrupted",
            Self::Terminated => "terminated",
        }
    }
}

/// Why a command failed: the exit code, a stable error key, a message and the
/// address and property involved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The exit code.
    pub code: ExitCode,
    /// The stable machine-readable key.
    pub error: String,
    /// The human-readable message.
    pub message: String,
    /// The document or entity address involved, or empty.
    pub address: String,
    /// The property involved, or empty.
    pub property: String,
}

impl Failure {
    /// Creates a failure without an address or property.
    pub fn new(code: ExitCode, error: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            error: error.into(),
            message: message.into(),
            address: String::new(),
            property: String::new(),
        }
    }

    /// Creates the failure of an error the command did not anticipate: a general
    /// failure whose message is the error's own text.
    pub fn uncaught(message: impl Into<String>) -> Self {
        Self::new(ExitCode::General, UNCAUGHT_ERROR, message)
    }

    /// Whether this failure came from an error the command did not anticipate.
    pub fn is_uncaught(&self) -> bool {
        self.code == ExitCode::General && self.error == UNCAUGHT_ERROR
    }

    /// Creates a failure about an address.
    pub fn at(
        code: ExitCode,
        error: impl Into<String>,
        message: impl Into<String>,
        address: impl Into<String>,
    ) -> Self {
        Self {
            address: address.into(),
            ..Self::new(code, error, message)
        }
    }

    /// Creates a failure about a property of an address.
    pub fn about(
        code: ExitCode,
        error: impl Into<String>,
        message: impl Into<String>,
        address: impl Into<String>,
        property: impl Into<String>,
    ) -> Self {
        Self {
            property: property.into(),
            ..Self::at(code, error, message, address)
        }
    }
}

/// How a result's value is laid out when rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// An object shown as name and value pairs.
    Fields,
    /// An array of objects shown as a table.
    Rows,
    /// An array of nodes shown as an indented tree.
    Tree,
    /// An array of scalars shown one per line.
    Lines,
    /// Nothing to show.
    None,
}

/// The outcome of a command: a shaped value with its events, or a failure.
#[derive(Clone, Debug)]
pub struct OpResult {
    /// The layout of the value.
    pub shape: Shape,
    /// The value.
    pub value: Value,
    /// The progress events emitted before the value.
    pub events: Vec<Value>,
    /// The failure, when the command failed.
    pub failure: Option<Failure>,
}

impl Default for OpResult {
    /// An empty field result.
    fn default() -> Self {
        Self {
            shape: Shape::Fields,
            value: Value::Null,
            events: Vec::new(),
            failure: None,
        }
    }
}

impl From<Failure> for OpResult {
    /// A failed result.
    fn from(failure: Failure) -> Self {
        Self {
            shape: Shape::None,
            value: Value::Null,
            events: Vec::new(),
            failure: Some(failure),
        }
    }
}

impl OpResult {
    /// Reports whether the command succeeded.
    pub const fn ok(&self) -> bool {
        self.failure.is_none()
    }

    /// The failure's exit code, or success.
    pub fn code(&self) -> ExitCode {
        self.failure
            .as_ref()
            .map_or(ExitCode::Success, |failure| failure.code)
    }

    /// The failure's error key, or empty on success.
    pub fn error_key(&self) -> &str {
        self.failure
            .as_ref()
            .map_or("", |failure| failure.error.as_str())
    }

    /// The failure's message, or empty on success.
    pub fn error_message(&self) -> &str {
        self.failure
            .as_ref()
            .map_or("", |failure| failure.message.as_str())
    }
}

/// The error key of a failure nothing anticipated.
const UNCAUGHT_ERROR: &str = "unexpected";

/// Builds a failed result without an address or property.
pub fn failed(code: ExitCode, error: impl Into<String>, message: impl Into<String>) -> OpResult {
    Failure::new(code, error, message).into()
}

/// Builds the failed result of an error the command did not anticipate: a
/// general failure whose message is the error's own text.
pub fn uncaught(message: impl Into<String>) -> OpResult {
    Failure::uncaught(message).into()
}

/// Builds a failed result about an address and a property.
pub fn failed_at(
    code: ExitCode,
    error: impl Into<String>,
    message: impl Into<String>,
    address: impl Into<String>,
    property: impl Into<String>,
) -> OpResult {
    Failure::about(code, error, message, address, property).into()
}

/// Builds a successful result of an object shown as name and value pairs.
pub fn fields(value: Value) -> OpResult {
    shaped(Shape::Fields, value)
}

/// Builds a successful result of an array of rows shown as a table.
pub fn rows(value: Value) -> OpResult {
    shaped(Shape::Rows, value)
}

/// Builds a successful result of nodes with label, detail and children.
pub fn tree(value: Value) -> OpResult {
    shaped(Shape::Tree, value)
}

/// Builds a successful result of scalars shown as plain lines.
pub fn lines(value: Value) -> OpResult {
    shaped(Shape::Lines, value)
}

/// Builds a successful result of a shape and a value.
fn shaped(shape: Shape, value: Value) -> OpResult {
    OpResult {
        shape,
        value,
        events: Vec::new(),
        failure: None,
    }
}
