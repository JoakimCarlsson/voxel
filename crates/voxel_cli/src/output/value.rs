//! The JSON value the command results are built from.
//!
//! It keeps whole numbers and fractions apart, because the writers print `2` for
//! an integer and `2.0` for a number, and it keeps object members in insertion
//! order.

use std::fmt::Write as _;

/// Numbers at or above this magnitude are not written with a fixed fraction.
const WHOLE_LIMIT: f64 = 1e15;
/// Significant digits of a fraction in text output.
const FRACTION_DIGITS: usize = 6;
/// Spaces per nesting level in pretty JSON.
const INDENT_WIDTH: usize = 2;

/// The type of data a [`Value`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    /// No value.
    Null,
    /// A boolean.
    Bool,
    /// A whole number.
    Int,
    /// A number with a fraction.
    Float,
    /// A string.
    String,
    /// An ordered list.
    Array,
    /// Members in insertion order.
    Object,
}

/// A JSON node: null, boolean, integer, float, string, array or object.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// No value.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// A whole number.
    Int(i64),
    /// A number with a fraction.
    Float(f64),
    /// A string.
    Text(String),
    /// An ordered list.
    Array(Vec<Value>),
    /// Members in insertion order.
    Object(Vec<(String, Value)>),
}

impl From<bool> for Value {
    /// Wraps a boolean.
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for Value {
    /// Wraps an integer.
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<f64> for Value {
    /// Wraps a number.
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

impl From<&str> for Value {
    /// Wraps a copy of the text.
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for Value {
    /// Wraps the text.
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&String> for Value {
    /// Wraps a copy of the text.
    fn from(value: &String) -> Self {
        Self::Text(value.clone())
    }
}

impl Value {
    /// Creates an empty object.
    pub const fn object() -> Self {
        Self::Object(Vec::new())
    }

    /// Creates an empty array.
    pub const fn array() -> Self {
        Self::Array(Vec::new())
    }

    /// Creates a string value.
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    /// Creates an integer value from a count.
    pub fn count(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }

    /// Creates an integer value.
    pub const fn integer(value: i64) -> Self {
        Self::Int(value)
    }

    /// Creates a number value.
    pub const fn number(value: f64) -> Self {
        Self::Float(value)
    }

    /// Creates a boolean value.
    pub const fn boolean(value: bool) -> Self {
        Self::Bool(value)
    }

    /// The kind of data held.
    pub const fn kind(&self) -> ValueKind {
        match self {
            Self::Null => ValueKind::Null,
            Self::Bool(_) => ValueKind::Bool,
            Self::Int(_) => ValueKind::Int,
            Self::Float(_) => ValueKind::Float,
            Self::Text(_) => ValueKind::String,
            Self::Array(_) => ValueKind::Array,
            Self::Object(_) => ValueKind::Object,
        }
    }

    /// Tells whether the value is null.
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// The boolean held; false for other kinds.
    pub const fn as_bool(&self) -> bool {
        matches!(self, Self::Bool(true))
    }

    /// The integer held, truncating a float; zero for other kinds.
    pub const fn as_int(&self) -> i64 {
        match self {
            Self::Int(value) => *value,
            Self::Float(value) => *value as i64,
            _ => 0,
        }
    }

    /// The number held, converting an integer; zero for other kinds.
    pub const fn as_number(&self) -> f64 {
        match self {
            Self::Int(value) => *value as f64,
            Self::Float(value) => *value,
            _ => 0.0,
        }
    }

    /// The string held; empty for other kinds.
    pub fn as_text(&self) -> &str {
        match self {
            Self::Text(value) => value,
            _ => "",
        }
    }

    /// A scalar as plain text, and an array or object as compact JSON.
    pub fn scalar_text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => number_text(*value),
            Self::Text(value) => value.clone(),
            Self::Array(_) | Self::Object(_) => write_json(self, false),
        }
    }

    /// Appends an item, turning the value into an array.
    pub fn push(&mut self, value: Self) {
        if let Self::Array(items) = self {
            items.push(value);
        } else {
            *self = Self::Array(vec![value]);
        }
    }

    /// Sets an object member, replacing an existing one in place, and turns the
    /// value into an object.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Self>) {
        let key = key.into();
        let value = value.into();
        if !matches!(self, Self::Object(_)) {
            *self = Self::object();
        }
        if let Self::Object(members) = self {
            match members.iter_mut().find(|(name, _)| *name == key) {
                Some((_, slot)) => *slot = value,
                None => members.push((key, value)),
            }
        }
    }

    /// Looks up an object member.
    pub fn find(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(members) => members
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Looks up an object member for modification.
    pub fn find_mut(&mut self, key: &str) -> Option<&mut Self> {
        match self {
            Self::Object(members) => members
                .iter_mut()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The array items; empty for other kinds.
    pub fn items(&self) -> &[Self] {
        match self {
            Self::Array(items) => items,
            _ => &[],
        }
    }

    /// The object members in insertion order; empty for other kinds.
    pub fn fields(&self) -> &[(String, Self)] {
        match self {
            Self::Object(members) => members,
            _ => &[],
        }
    }

    /// Tells whether the value has no items and no members.
    pub fn is_empty(&self) -> bool {
        self.items().is_empty() && self.fields().is_empty()
    }

    /// The member count of an object, or the item count otherwise.
    pub fn len(&self) -> usize {
        match self {
            Self::Object(members) => members.len(),
            other => other.items().len(),
        }
    }

    /// Converts a document value, reading a whole number as an integer.
    pub fn from_document(source: &voxel_document::Value) -> Self {
        match source {
            voxel_document::Value::Null => Self::Null,
            voxel_document::Value::Bool(value) => Self::Bool(*value),
            voxel_document::Value::Number(value) => {
                if *value == value.floor() && value.abs() < WHOLE_LIMIT {
                    Self::Int(*value as i64)
                } else {
                    Self::Float(*value)
                }
            }
            voxel_document::Value::String(value) => Self::Text(value.clone()),
            voxel_document::Value::Array(items) => {
                Self::Array(items.iter().map(Self::from_document).collect())
            }
            voxel_document::Value::Object(members) => Self::Object(
                members
                    .iter()
                    .map(|(key, value)| (key.clone(), Self::from_document(value)))
                    .collect(),
            ),
        }
    }

    /// Converts to a document value.
    pub fn to_document(&self) -> voxel_document::Value {
        match self {
            Self::Null => voxel_document::Value::Null,
            Self::Bool(value) => voxel_document::Value::Bool(*value),
            Self::Int(value) => voxel_document::Value::Number(*value as f64),
            Self::Float(value) => voxel_document::Value::Number(*value),
            Self::Text(value) => voxel_document::Value::String(value.clone()),
            Self::Array(items) => {
                voxel_document::Value::Array(items.iter().map(Self::to_document).collect())
            }
            Self::Object(members) => voxel_document::Value::Object(
                members
                    .iter()
                    .map(|(key, value)| (key.clone(), value.to_document()))
                    .collect(),
            ),
        }
    }
}

/// Formats a number like `printf("%.{precision}g")`.
fn format_general(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    let scientific = format!("{:.*e}", precision - 1, value);
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let limit = i32::try_from(precision).unwrap_or(i32::MAX);
    if exponent < -4 || exponent >= limit {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", strip_zeros(mantissa), exponent.abs());
    }
    let decimals = usize::try_from((limit - 1 - exponent).max(0)).unwrap_or(0);
    strip_zeros(&format!("{value:.decimals$}")).to_owned()
}

/// Removes trailing zeros after a decimal point, and the point itself when no
/// digit follows it.
fn strip_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

/// Formats a double, keeping a trailing `.0` on whole values.
pub fn number_text(value: f64) -> String {
    if value == value.floor() && value.abs() < WHOLE_LIMIT {
        format!("{value:.1}")
    } else {
        format_general(value, FRACTION_DIGITS)
    }
}

/// Formats a double like `printf("%g")`, the compact form of a single-precision
/// number.
pub fn general_text(value: f64) -> String {
    format_general(value, FRACTION_DIGITS)
}

/// Appends a quoted, escaped JSON string.
fn write_escaped(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// Appends the JSON for a value, recursing into arrays and objects.
fn write_value(out: &mut String, value: &Value, pretty: bool, depth: usize) {
    let pad = if pretty {
        " ".repeat((depth + 1) * INDENT_WIDTH)
    } else {
        String::new()
    };
    let close_pad = if pretty {
        " ".repeat(depth * INDENT_WIDTH)
    } else {
        String::new()
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Int(number) => out.push_str(&number.to_string()),
        Value::Float(number) => out.push_str(&number_text(*number)),
        Value::Text(text) => write_escaped(out, text),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    out.push_str(&pad);
                }
                write_value(out, item, pretty, depth + 1);
            }
            if pretty {
                out.push('\n');
                out.push_str(&close_pad);
            }
            out.push(']');
        }
        Value::Object(members) if members.is_empty() => out.push_str("{}"),
        Value::Object(members) => {
            out.push('{');
            for (index, (key, member)) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    out.push_str(&pad);
                }
                write_escaped(out, key);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                write_value(out, member, pretty, depth + 1);
            }
            if pretty {
                out.push('\n');
                out.push_str(&close_pad);
            }
            out.push('}');
        }
    }
}

/// Serialises a value as JSON, indented with two spaces when `pretty`.
pub fn write_json(value: &Value, pretty: bool) -> String {
    let mut out = String::new();
    write_value(&mut out, value, pretty, 0);
    out
}

/// Parses a complete JSON document; `None` on a syntax error or trailing text.
pub fn read_json(source: &str) -> Option<Value> {
    voxel_document::parse_json(source)
        .ok()
        .map(|parsed| Value::from_document(&parsed))
}
