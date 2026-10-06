//! The command value, its JSON text, the output formats and the writer shapes.

use voxel_cli::output::ExitCode;
use voxel_cli::output::{
    Failure, Format, Value, ValueKind, read_json, render, render_failure, rows, tree, write_json,
};

use crate::common::{contains, count_at, flag_at, number_at, some, text_at};

/// Builds, writes, parses and rewrites a value and reads the format names.
#[test]
fn value_round_trip() {
    let mut object = Value::object();
    object.set("name", "Key light");
    object.set("count", 3_i64);
    object.set("range", 6.5);
    object.set("enabled", true);
    let mut list = Value::array();
    list.push(Value::text("a"));
    list.push(Value::text("b"));
    object.set("tags", list);

    let text = write_json(&object, false);
    assert!(contains(&text, "\"name\":\"Key light\""));
    assert!(contains(&text, "\"count\":3"));
    assert!(contains(&text, "\"enabled\":true"));
    assert!(contains(&text, "\"tags\":[\"a\",\"b\"]"));

    let parsed = some(read_json(&text), "the written text to parse");
    assert_eq!(text_at(&parsed, "name"), "Key light");
    assert_eq!(number_at(&parsed, "count"), 3);
    assert!(flag_at(&parsed, "enabled"));
    assert_eq!(count_at(&parsed, "tags"), 2);
    assert_eq!(write_json(&parsed, false), text);
    assert_eq!(parsed.kind(), ValueKind::Object);

    assert!(read_json("{\"broken\":").is_none());
    assert!(read_json("").is_none());
    assert!(read_json("  [1, 2, 3] ").is_some());

    let mut escaped = Value::object();
    escaped.set("text", "tab\there\nline\"quote\"");
    let round = some(
        read_json(&write_json(&escaped, false)),
        "the escaped text to parse",
    );
    assert_eq!(text_at(&round, "text"), "tab\there\nline\"quote\"");

    let mut format = Format::Human;
    if let Some(chosen) = Format::from_key("json") {
        format = chosen;
    }
    assert_eq!(format, Format::Json);
    if let Some(chosen) = Format::from_key("ndjson") {
        format = chosen;
    }
    assert_eq!(format, Format::Ndjson);
    if let Some(chosen) = Format::from_key("tsv") {
        format = chosen;
    }
    assert_eq!(format, Format::Tsv);
    assert!(Format::from_key("yaml").is_none());
    if let Some(chosen) = Format::from_key("yaml") {
        format = chosen;
    }
    assert_eq!(format, Format::Tsv);
    assert_eq!(Format::Human.key(), "human");
}

/// Renders rows, trees and failures in every format.
#[test]
fn writer_shapes() {
    let mut table = Value::array();
    let mut first = Value::object();
    first.set("path", "scenes/main.scene");
    first.set("kind", "scene");
    let mut nested = Value::array();
    nested.push(Value::text("ignored"));
    first.set("children", nested);
    table.push(first);

    let result = rows(table);
    let tsv = render(&result, Format::Tsv, false);
    assert!(contains(&tsv, "path\tkind"));
    assert!(!contains(&tsv, "children"));
    assert!(contains(&tsv, "scenes/main.scene\tscene"));

    let human = render(&result, Format::Human, false);
    assert!(contains(&human, "scenes/main.scene"));

    let json = render(&result, Format::Json, false);
    assert!(contains(&json, "children"));

    let mut nodes = Value::array();
    let mut root = Value::object();
    root.set("label", "Root");
    root.set("detail", "");
    let mut children = Value::array();
    let mut leaf = Value::object();
    leaf.set("label", "Child");
    leaf.set("detail", "voxel.point_light");
    children.push(leaf);
    root.set("children", children);
    nodes.push(root);

    let as_tree = tree(nodes);
    let drawn = render(&as_tree, Format::Human, false);
    assert!(contains(&drawn, "Root\n"));
    assert!(contains(&drawn, "  Child  voxel.point_light"));
    let flat = render(&as_tree, Format::Tsv, false);
    assert!(contains(&flat, "depth"));
    assert!(contains(&flat, "1\tChild"));

    let problem = Failure::about(
        ExitCode::Validation,
        "property_out_of_range",
        "range is 0 to 50",
        "Levels/arena.scene#3f2a1c",
        "voxel.point_light.range",
    );
    let json_error = render_failure(&problem, Format::Json, false);
    assert!(contains(&json_error, "\"code\":5"));
    assert!(contains(&json_error, "\"error\":\"property_out_of_range\""));
    assert!(contains(
        &json_error,
        "\"address\":\"Levels/arena.scene#3f2a1c\""
    ));
    assert!(contains(
        &json_error,
        "\"property\":\"voxel.point_light.range\""
    ));
    let human_error = render_failure(&problem, Format::Human, false);
    assert!(contains(&human_error, "range is 0 to 50"));
}
