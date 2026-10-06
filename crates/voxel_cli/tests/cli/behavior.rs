//! Generating behaviour sources from recipes.

use std::fs;

use voxel_cli::output::ValueKind;

use crate::common::{TempProject, contains, read, text_at};

/// Gives the project a manifest so behaviours can be created.
fn make_buildable(project: &TempProject) {
    let _ = fs::write(
        project.root().join("Cargo.toml"),
        "[package]\nname = \"sample\"\n",
    );
}

/// Lists the available recipes.
#[test]
fn behavior_recipes() {
    let project = TempProject::standard();

    let listed = project.run(&["behavior", "recipes"]);
    assert!(listed.result.ok());
    assert_eq!(listed.result.value.kind(), ValueKind::Array);
    assert!(!listed.result.value.items().is_empty());

    let mut found_ray_cast = false;
    let mut found_audio = false;
    for row in listed.result.value.items() {
        assert!(!text_at(row, "recipe").is_empty());
        assert!(!text_at(row, "summary").is_empty());
        found_ray_cast = found_ray_cast || text_at(row, "recipe") == "ray-cast";
        found_audio = found_audio || text_at(row, "recipe") == "audio";
    }
    assert!(found_ray_cast);
    assert!(found_audio);
}

/// Generates a behaviour from the audio recipe.
#[test]
fn behavior_with_audio_recipe() {
    let project = TempProject::new("behavior-audio");
    make_buildable(&project);

    let made = project.run(&["behavior", "new", "Chime", "--with", "audio"]);
    assert!(made.result.ok());

    let source = read(std::path::Path::new(&text_at(&made.result.value, "source")));
    assert!(contains(
        &source,
        "use voxel_engine::audio::{OneShot, bus_names};"
    ));
    assert!(contains(&source, "OneShot::new(self.resource)"));
    assert!(contains(&source, "play_one_shot(&shot)"));
    assert!(contains(&source, "key: \"sound\".to_owned()"));
    assert!(contains(&source, "audio_resource_handle"));
}

/// Generates a behaviour from the ray cast recipe.
#[test]
fn behavior_with_recipes() {
    let project = TempProject::new("behavior-with");
    make_buildable(&project);

    let made = project.run(&["behavior", "new", "Carry", "--with", "ray-cast"]);
    assert!(made.result.ok());

    let source = read(std::path::Path::new(&text_at(&made.result.value, "source")));
    assert!(contains(
        &source,
        "use voxel_engine::physics::collision::ray_cast;"
    ));
    assert!(contains(&source, "context.scene.ray_cast(&query)"));
    assert!(contains(&source, "key: \"reach\".to_owned()"));
    assert!(contains(&source, "if key == \"reach\""));
    assert!(contains(&source, "pub struct Carry"));
    assert!(contains(&source, "impl Behavior for Carry"));

    let modules = read(&project.root().join("src/behaviors/mod.rs"));
    assert!(contains(&modules, "mod carry;"));
    assert!(contains(&modules, "carry::register(registry);"));
}

/// Rejects a recipe that does not exist and names the ones that do.
#[test]
fn behavior_rejects_unknown_recipe() {
    let project = TempProject::new("behavior-unknown");
    make_buildable(&project);

    let made = project.run(&["behavior", "new", "Carry", "--with", "teleport"]);
    assert!(!made.result.ok());
    assert_eq!(made.result.error_key(), "unknown_recipe");
    assert!(contains(made.result.error_message(), "ray-cast"));
}
