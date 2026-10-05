//! The output formats: human, JSON, newline-delimited JSON and tab-separated
//! values, all derived from the shape of a result.

use super::result::{Failure, OpResult, Shape};
use super::value::{Value, ValueKind, write_json};

/// The ANSI sequence that dims text.
const DIM: &str = "\x1b[2m";
/// The ANSI sequence that colours text red.
const RED: &str = "\x1b[31m";
/// The ANSI sequence that resets colours.
const PLAIN: &str = "\x1b[0m";

/// The output formats the command can write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Aligned text for a terminal.
    Human,
    /// One indented JSON document.
    Json,
    /// One compact JSON document per line.
    Ndjson,
    /// Tab-separated values.
    Tsv,
}

impl Format {
    /// The name of the format as `--format` accepts it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Json => "json",
            Self::Ndjson => "ndjson",
            Self::Tsv => "tsv",
        }
    }

    /// Looks up a format by name.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "human" => Some(Self::Human),
            "json" => Some(Self::Json),
            "ndjson" => Some(Self::Ndjson),
            "tsv" => Some(Self::Tsv),
            _ => None,
        }
    }

    /// Whether the format is one of the JSON forms.
    const fn is_json(self) -> bool {
        matches!(self, Self::Json | Self::Ndjson)
    }
}

/// Escapes tabs and newlines in a cell and drops carriage returns.
fn escaped_cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

/// Whether a value is an array or an object.
fn is_nested(value: &Value) -> bool {
    matches!(value.kind(), ValueKind::Array | ValueKind::Object)
}

/// Collects the scalar column names of a table in first-seen order, without
/// columns that hold arrays or objects in any row.
fn column_names(table: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut nested: Vec<String> = Vec::new();
    for row in table.items() {
        for (name, value) in row.fields() {
            if is_nested(value) {
                nested.push(name.clone());
                continue;
            }
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names.retain(|name| !nested.contains(name));
    names
}

/// Reads a row's field as text, empty when the field is missing.
fn cell_of(row: &Value, name: &str) -> String {
    row.find(name).map(Value::scalar_text).unwrap_or_default()
}

/// Appends an object's fields as aligned name and value lines.
fn human_fields(out: &mut String, value: &Value, indent: usize) {
    let width = value
        .fields()
        .iter()
        .filter(|(_, entry)| !is_nested(entry))
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or(0);
    for (name, entry) in value.fields() {
        out.push_str(&" ".repeat(indent));
        out.push_str(name);
        out.push(':');
        if !is_nested(entry) {
            out.push_str(&" ".repeat(width - name.len() + 1));
        }
        human_value(out, entry, indent);
    }
}

/// Appends one field value, nesting objects and arrays below it.
fn human_value(out: &mut String, value: &Value, indent: usize) {
    match value {
        Value::Object(_) => {
            out.push('\n');
            human_fields(out, value, indent + 2);
        }
        Value::Array(items) => {
            if items.is_empty() {
                out.push('\n');
                return;
            }
            out.push('\n');
            for item in items {
                if matches!(item, Value::Object(_)) {
                    human_fields(out, item, indent + 2);
                    out.push('\n');
                } else {
                    out.push_str(&" ".repeat(indent + 2));
                    out.push_str(&item.scalar_text());
                    out.push('\n');
                }
            }
        }
        other => {
            out.push_str(&other.scalar_text());
            out.push('\n');
        }
    }
}

/// Appends a table with padded columns and a header, dimmed when coloured.
fn human_table(out: &mut String, table: &Value, color: bool) {
    let names = column_names(table);
    if names.is_empty() {
        return;
    }
    let mut widths: Vec<usize> = names.iter().map(String::len).collect();
    for row in table.items() {
        for (index, name) in names.iter().enumerate() {
            widths[index] = widths[index].max(cell_of(row, name).len());
        }
    }
    if color {
        out.push_str(DIM);
    }
    for (index, name) in names.iter().enumerate() {
        out.push_str(name);
        if index + 1 < names.len() {
            out.push_str(&" ".repeat(widths[index] - name.len() + 2));
        }
    }
    if color {
        out.push_str(PLAIN);
    }
    out.push('\n');
    for row in table.items() {
        for (index, name) in names.iter().enumerate() {
            let cell = cell_of(row, name);
            out.push_str(&cell);
            if index + 1 < names.len() {
                out.push_str(&" ".repeat(widths[index] - cell.len() + 2));
            }
        }
        out.push('\n');
    }
}

/// Appends tree nodes with two spaces of indentation per depth.
fn human_tree(out: &mut String, nodes: &Value, depth: usize) {
    for node in nodes.items() {
        out.push_str(&" ".repeat(depth * 2));
        if let Some(label) = node.find("label") {
            out.push_str(&label.scalar_text());
        }
        if let Some(detail) = node.find("detail") {
            let text = detail.scalar_text();
            if !text.is_empty() {
                out.push_str("  ");
                out.push_str(&text);
            }
        }
        out.push('\n');
        if let Some(children) = node.find("children") {
            human_tree(out, children, depth + 1);
        }
    }
}

/// Flattens tree nodes into rows with a depth column, parents before children.
fn flatten_tree(nodes: &Value, depth: usize, table: &mut Value) {
    for node in nodes.items() {
        let mut row = Value::object();
        row.set("depth", Value::count(depth));
        for (name, entry) in node.fields() {
            if name != "children" {
                row.set(name.as_str(), entry.clone());
            }
        }
        table.push(row);
        if let Some(children) = node.find("children") {
            flatten_tree(children, depth + 1, table);
        }
    }
}

/// Appends a table as tab-separated values with a header row.
fn tsv_table(out: &mut String, table: &Value) {
    let names = column_names(table);
    for (index, name) in names.iter().enumerate() {
        out.push_str(name);
        out.push(if index + 1 < names.len() { '\t' } else { '\n' });
    }
    for row in table.items() {
        for (index, name) in names.iter().enumerate() {
            out.push_str(&escaped_cell(&cell_of(row, name)));
            out.push(if index + 1 < names.len() { '\t' } else { '\n' });
        }
    }
}

/// Renders a result for the human format.
fn render_human(result: &OpResult, color: bool) -> String {
    let mut out = String::new();
    match result.shape {
        Shape::Fields => human_fields(&mut out, &result.value, 0),
        Shape::Rows => human_table(&mut out, &result.value, color),
        Shape::Tree => human_tree(&mut out, &result.value, 0),
        Shape::Lines => {
            for item in result.value.items() {
                out.push_str(&item.scalar_text());
                out.push('\n');
            }
        }
        Shape::None => {}
    }
    out
}

/// Renders a result for the tab-separated format.
fn render_tsv(result: &OpResult) -> String {
    let mut out = String::new();
    match result.shape {
        Shape::Fields => {
            for (name, entry) in result.value.fields() {
                out.push_str(name);
                out.push('\t');
                out.push_str(&escaped_cell(&entry.scalar_text()));
                out.push('\n');
            }
        }
        Shape::Rows => tsv_table(&mut out, &result.value),
        Shape::Tree => {
            let mut table = Value::array();
            flatten_tree(&result.value, 0, &mut table);
            tsv_table(&mut out, &table);
        }
        Shape::Lines => {
            for item in result.value.items() {
                out.push_str(&escaped_cell(&item.scalar_text()));
                out.push('\n');
            }
        }
        Shape::None => {}
    }
    out
}

/// Renders a result for standard output; empty when it has nothing to show.
pub fn render(result: &OpResult, format: Format, color: bool) -> String {
    if result.shape == Shape::None && result.value.is_null() {
        return String::new();
    }
    if format.is_json() {
        return write_json(&result.value, format == Format::Json) + "\n";
    }
    if format == Format::Human {
        return render_human(result, color);
    }
    render_tsv(result)
}

/// Renders a failure for standard error, ending in a newline.
pub fn render_failure(failure: &Failure, format: Format, color: bool) -> String {
    if format.is_json() {
        let mut object = Value::object();
        object.set("code", i64::from(failure.code.number()));
        object.set("error", failure.error.as_str());
        object.set("message", failure.message.as_str());
        if !failure.address.is_empty() {
            object.set("address", failure.address.as_str());
        }
        if !failure.property.is_empty() {
            object.set("property", failure.property.as_str());
        }
        return write_json(&object, false) + "\n";
    }
    let mut out = String::new();
    if color {
        out.push_str(RED);
    }
    out.push_str(&failure.message);
    if !failure.address.is_empty() {
        out.push_str(" (");
        out.push_str(&failure.address);
        if !failure.property.is_empty() {
            out.push(' ');
            out.push_str(&failure.property);
        }
        out.push(')');
    }
    if color {
        out.push_str(PLAIN);
    }
    out.push('\n');
    out
}

/// Renders one progress event: JSON in the JSON formats, its message line
/// otherwise, and empty when it has no message.
pub fn render_event(event: &Value, format: Format) -> String {
    if format.is_json() {
        return write_json(event, false) + "\n";
    }
    event
        .find("message")
        .map(|message| message.scalar_text() + "\n")
        .unwrap_or_default()
}
