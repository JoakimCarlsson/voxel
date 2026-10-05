//! What a command produces and how it is written: the value tree, the result
//! with its exit codes and the output formats.

mod result;
mod value;
mod writer;

pub use result::{
    ExitCode, Failure, OpResult, Shape, failed, failed_at, fields, lines, rows, tree, uncaught,
};
pub use value::{Value, ValueKind, general_text, number_text, read_json, write_json};
pub use writer::{Format, render, render_event, render_failure};
