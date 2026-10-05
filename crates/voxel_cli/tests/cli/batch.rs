//! Applying a batch of commands as one unit.

use std::fs;
use std::path::Path;

use voxel_authoring::document::nodes::node_name;
use voxel_cli::output::ExitCode;

use crate::common::{
    TempProject, address_of, contains, count_at, flag_at, load_scene, number_at, property_float,
    some,
};

/// Writes the text of a batch file.
fn write_batch(path: &Path, text: &str) {
    let _ = fs::write(path, text);
}

/// Dry-runs, applies and refuses batches and rejects nested and missing ones.
#[test]
fn batch_apply() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);
    let child = address_of(project.sample().child);

    let batch = project.root().join("edits.txt");
    write_batch(
        &batch,
        &format!(
            "# a batch\nentity rename {child} \"Second child\"\ncomponent set {light} voxel.point_light.range=7.5\n"
        ),
    );

    let dry = project.run(&["apply", "edits.txt", "--dry-run"]);
    assert!(dry.result.ok());
    assert!(flag_at(&dry.result.value, "dry_run"));
    assert_eq!(count_at(&dry.result.value, "would_apply"), 2);
    assert_eq!(load_scene(&project.scene_path()).content.entities.len(), 3);
    assert_eq!(
        node_name(
            &load_scene(&project.scene_path()).content,
            project.sample().child
        ),
        "Child"
    );

    let applied = project.run(&["apply", "edits.txt"]);
    assert!(applied.result.ok());
    assert_eq!(number_at(&applied.result.value, "commands"), 2);
    let saved = load_scene(&project.scene_path());
    assert_eq!(
        node_name(&saved.content, project.sample().child),
        "Second child"
    );
    let entity = some(
        saved.content.find_entity(project.sample().light),
        "the light",
    );
    let component = some(
        entity.find_component("voxel.point_light"),
        "the light component",
    );
    assert_eq!(property_float(component, "range"), 7.5);

    write_batch(
        &batch,
        &format!(
            "entity rename {child} \"Third child\"\ncomponent set {light} voxel.point_light.range=9000\n"
        ),
    );
    let refused = project.run(&["apply", "edits.txt"]);
    assert!(!refused.result.ok());
    assert_eq!(refused.result.code(), ExitCode::Validation);
    assert!(contains(refused.result.error_message(), "line 2"));
    assert_eq!(
        node_name(
            &load_scene(&project.scene_path()).content,
            project.sample().child
        ),
        "Second child"
    );

    write_batch(&batch, "apply edits.txt\n");
    let nested = project.run(&["apply", "edits.txt"]);
    assert!(!nested.result.ok());
    assert_eq!(nested.result.error_key(), "nested_apply");

    let missing = project.run(&["apply", "nothing.txt"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.error_key(), "no_such_file");
}
