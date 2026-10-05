//! The number and string formatting the capture file and the trace use.

use std::fmt::Write as _;

use voxel_document::{Value, write_json};

/// Appends a decimal integer.
pub fn append_integer(out: &mut String, value: i64) {
    let _ = write!(out, "{value}");
}

/// Appends a fixed-point decimal with `precision` digits after the point.
pub fn append_fixed(out: &mut String, value: f64, precision: usize) {
    if value.is_nan() {
        out.push_str("nan");
    } else if value.is_infinite() {
        out.push_str(if value < 0.0 { "-inf" } else { "inf" });
    } else {
        let _ = write!(out, "{value:.precision$}");
    }
}

/// Encodes text as a JSON string literal without a trailing newline.
pub fn quoted_json(text: &str) -> String {
    let mut quoted = write_json(&Value::text(text));
    while quoted.ends_with(['\n', '\r']) {
        quoted.pop();
    }
    quoted
}
