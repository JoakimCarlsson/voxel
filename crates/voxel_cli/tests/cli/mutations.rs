//! Commands that edit scenes, entities, components, assets and settings, and
//! the project lock they take.

use std::fs;
use std::path::Path;

use voxel_authoring::document::nodes::{node_name, node_sibling_index, node_transform};
use voxel_cli::command::parse_address;
use voxel_cli::ops::lock::{ProjectLock, current_process_id, process_alive, project_lock_path};
use voxel_cli::output::ExitCode;
use voxel_document::{Tonemapper, meta_path};

use crate::common::{
    TempProject, address_of, contains, count_at, flag_at, load_scene, property_float, some, text_at,
};

/// The point light range of the sample light as saved on disk.
fn saved_light_range(project: &TempProject) -> f32 {
    let saved = load_scene(&project.scene_path());
    let entity = some(
        saved.content.find_entity(project.sample().light),
        "the light",
    );
    let component = some(
        entity.find_component("voxel.point_light"),
        "the light component",
    );
    property_float(component, "range")
}

/// Creates, renames, reparents, reorders and deletes an entity and rejects a
/// cycle and an unknown type.
#[test]
fn entity_structure() {
    let project = TempProject::standard();
    let root = address_of(project.sample().parent);

    let made = project.run(&[
        "entity",
        "create",
        "scenes/main.scene",
        "--parent",
        &root,
        "--type",
        "voxel.point_light",
        "--name",
        "Fill light",
    ]);
    assert!(made.result.ok());
    assert_eq!(text_at(&made.result.value, "name"), "Fill light");
    assert_eq!(text_at(&made.result.value, "command"), "Create Entity");
    let created = text_at(&made.result.value, "address");
    assert!(contains(&created, "scenes/main.scene#"));

    let parsed = some(parse_address(&created), "the created address");
    let mut saved = load_scene(&project.scene_path());
    assert_eq!(saved.content.entities.len(), 4);
    let record = some(
        saved.content.find_entity(parsed.entity),
        "the created entity",
    );
    assert_eq!(record.name, "Fill light");
    assert!(record.find_component("voxel.point_light").is_some());

    let renamed = project.run(&["entity", "rename", &created, "Rim light"]);
    assert!(renamed.result.ok());
    saved = load_scene(&project.scene_path());
    assert_eq!(node_name(&saved.content, parsed.entity), "Rim light");

    let reparented = project.run(&["entity", "reparent", &created, "--parent", ""]);
    assert!(reparented.result.ok());
    saved = load_scene(&project.scene_path());
    assert!(!saved.content.node_parent(parsed.entity).valid());

    let reordered = project.run(&["entity", "reorder", &created, "0"]);
    assert!(reordered.result.ok());
    saved = load_scene(&project.scene_path());
    assert_eq!(node_sibling_index(&saved.content, parsed.entity), 0);

    let removed = project.run(&["entity", "delete", &created]);
    assert!(removed.result.ok());
    saved = load_scene(&project.scene_path());
    assert_eq!(saved.content.entities.len(), 3);
    assert!(!saved.content.has_node(parsed.entity));

    let cycle = project.run(&[
        "entity",
        "reparent",
        &address_of(project.sample().parent),
        "--parent",
        &address_of(project.sample().child),
    ]);
    assert!(!cycle.result.ok());
    assert_eq!(cycle.result.error_key(), "cycle");

    let unknown_type = project.run(&[
        "entity",
        "create",
        "scenes/main.scene",
        "--type",
        "game.nothing",
    ]);
    assert!(!unknown_type.result.ok());
    assert_eq!(unknown_type.result.error_key(), "unknown_component_type");
    assert_eq!(unknown_type.result.code(), ExitCode::Validation);
}

/// Reads and writes an entity transform and rejects a malformed vector.
#[test]
fn entity_transform() {
    let project = TempProject::standard();
    let child = address_of(project.sample().child);

    let read = project.run(&["entity", "transform", &child]);
    assert!(read.result.ok());
    assert!(read.result.value.find("transform").is_some());

    let moved = project.run(&[
        "entity",
        "transform",
        &child,
        "--position",
        "1,2,3",
        "--scale",
        "2,2,2",
    ]);
    assert!(moved.result.ok());
    let saved = load_scene(&project.scene_path());
    let placed = node_transform(&saved.content, project.sample().child);
    assert_eq!(placed.origin.x, 1.0);
    assert_eq!(placed.origin.y, 2.0);
    assert_eq!(placed.origin.z, 3.0);
    assert!(placed.basis.x.length() > 1.9);

    let wrong = project.run(&["entity", "transform", &child, "--position", "nope"]);
    assert!(!wrong.result.ok());
    assert_eq!(wrong.result.error_key(), "bad_vector");
}

/// Adds, sets, resets and removes components and rejects bad assignments.
#[test]
fn component_edits() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);
    let child = address_of(project.sample().child);

    let added = project.run(&["component", "add", &child, "voxel.camera"]);
    assert!(added.result.ok());
    assert!(!text_at(&added.result.value, "component").is_empty());
    let saved = load_scene(&project.scene_path());
    assert!(
        some(
            saved.content.find_entity(project.sample().child),
            "the child"
        )
        .find_component("voxel.camera")
        .is_some()
    );

    let set = project.run(&["component", "set", &light, "voxel.point_light.range=6.0"]);
    assert!(set.result.ok());
    assert_eq!(saved_light_range(&project), 6.0);

    let out_of_range = project.run(&["component", "set", &light, "voxel.point_light.range=5000"]);
    assert!(!out_of_range.result.ok());
    assert_eq!(out_of_range.result.error_key(), "property_out_of_range");
    assert_eq!(out_of_range.result.code(), ExitCode::Validation);
    assert!(
        out_of_range
            .result
            .failure
            .as_ref()
            .is_some_and(|failure| failure.property == "voxel.point_light.range")
    );

    let unknown_property =
        project.run(&["component", "set", &light, "voxel.point_light.nothing=1"]);
    assert!(!unknown_property.result.ok());
    assert_eq!(unknown_property.result.error_key(), "unknown_property");

    let bad_assignment = project.run(&["component", "set", &light, "nonsense"]);
    assert!(!bad_assignment.result.ok());
    assert_eq!(bad_assignment.result.error_key(), "bad_assignment");

    let reset = project.run(&["component", "reset", &light, "voxel.point_light"]);
    assert!(reset.result.ok());
    assert_ne!(saved_light_range(&project), 6.0);

    let gone = project.run(&["component", "remove", &light, "voxel.point_light"]);
    assert!(gone.result.ok());
    let saved = load_scene(&project.scene_path());
    assert!(
        some(
            saved.content.find_entity(project.sample().light),
            "the light"
        )
        .find_component("voxel.point_light")
        .is_none()
    );

    let missing = project.run(&["component", "remove", &light, "voxel.point_light"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.error_key(), "no_such_component");
}

/// Applies nothing under --dry-run.
#[test]
fn dry_run() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);
    let set = project.run(&[
        "component",
        "set",
        &light,
        "voxel.point_light.range=6.0",
        "--dry-run",
    ]);
    assert!(set.result.ok());
    assert!(flag_at(&set.result.value, "dry_run"));
    assert_eq!(text_at(&set.result.value, "command"), "Set Property");
    assert_ne!(saved_light_range(&project), 6.0);

    let removed = project.run(&["entity", "delete", &light, "--dry-run"]);
    assert!(removed.result.ok());
    assert!(flag_at(&removed.result.value, "dry_run"));
    assert_eq!(load_scene(&project.scene_path()).content.entities.len(), 3);
}

/// Creates, moves and removes scene files and edits scene settings.
#[test]
fn scene_and_asset_edits() {
    let project = TempProject::standard();

    let made = project.run(&["scene", "new", "scenes/second.scene"]);
    assert!(made.result.ok());
    assert!(!text_at(&made.result.value, "asset").is_empty());

    let folder = project.run(&["asset", "folder", "levels"]);
    assert!(folder.result.ok());

    let moved = project.run(&[
        "asset",
        "move",
        "scenes/second.scene",
        "levels/second.scene",
    ]);
    assert!(moved.result.ok());
    assert!(project.root().join("levels").join("second.scene").exists());
    assert!(
        project
            .root()
            .join("levels")
            .join("second.scene.meta")
            .exists()
    );
    assert!(!project.root().join("scenes").join("second.scene").exists());

    let clash = project.run(&[
        "asset",
        "move",
        "levels/second.scene",
        "levels/second.scene",
    ]);
    assert!(!clash.result.ok());
    assert_eq!(clash.result.error_key(), "already_exists");

    let gone = project.run(&["asset", "remove", "levels/second.scene"]);
    assert!(gone.result.ok());
    assert!(
        !project
            .root()
            .join("levels")
            .join("second.scene.meta")
            .exists()
    );

    let settings = project.run(&[
        "scene",
        "settings",
        "scenes/main.scene",
        "environment.exposure=1.5",
        "environment.tonemapper=linear",
    ]);
    assert!(settings.result.ok());
    let saved = load_scene(&project.scene_path());
    assert_eq!(saved.settings.environment.exposure, 1.5);
    assert_eq!(saved.settings.environment.tonemapper, Tonemapper::Linear);

    let unknown = project.run(&[
        "scene",
        "settings",
        "scenes/main.scene",
        "environment.nope=1",
    ]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.error_key(), "unknown_setting");
}

/// Imports models without sidecars, once.
#[test]
fn reimport() {
    let project = TempProject::standard();
    let model = project.root().join("vox").join("block.vox");
    let _ = fs::write(&model, "not really a model");

    let planned = project.run(&["asset", "reimport", "--dry-run"]);
    assert!(planned.result.ok());
    assert_eq!(count_at(&planned.result.value, "imported"), 1);
    assert!(!meta_path(&model).exists());

    let imported = project.run(&["asset", "reimport"]);
    assert!(imported.result.ok());
    assert_eq!(count_at(&imported.result.value, "imported"), 1);
    assert!(meta_path(&model).exists());

    let listed = project.run(&["asset", "list", "--kind", "vox"]);
    assert!(listed.result.ok());
    assert_eq!(listed.result.value.items().len(), 1);

    let again = project.run(&["asset", "reimport"]);
    assert!(again.result.ok());
    assert_eq!(count_at(&again.result.value, "imported"), 0);
}

/// Takes the project lock, replaces one left by a dead process and tells live
/// processes from dead ones.
#[test]
fn project_lock() {
    let project = TempProject::standard();
    let mut held = ProjectLock::default();
    assert!(held.acquire(project.root()).is_none());

    let lock: &Path = &project_lock_path(project.root());
    let _ = fs::write(lock, "2147483646");

    let mut second = ProjectLock::default();
    let stolen = second.acquire(project.root());
    assert!(stolen.is_none());
    assert!(second.held());

    let _ = fs::write(lock, current_process_id().to_string());
    assert!(process_alive(current_process_id()));
    assert!(!process_alive(0));
}
