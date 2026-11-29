//! `voxel project publish`: the published directory, the dry run and the
//! failure without a game.

use voxel_document::ProjectSettings;
use voxel_project::{load_project, save_project};

use crate::common::{TempDirectory, TempProject, number_at, text_at, write_bytes};

/// Names a built game executable in the project's settings and writes it.
fn with_built_game(project: &TempProject) {
    let settings = ProjectSettings {
        game_executable: "bin/game".to_owned(),
        ..load_project(project.root())
    };
    assert!(save_project(project.root(), &settings));
    write_bytes(&project.root().join("bin").join("game"), b"binary");
}

/// Publishes the built game, named after the project, with its asset pack and
/// settings.
#[test]
fn publishes_a_built_game() {
    let project = TempProject::new("publish");
    with_built_game(&project);
    let output = TempDirectory::new("published");
    let destination = output.path().to_string_lossy().into_owned();

    let planned = project.run(&[
        "project",
        "publish",
        &destination,
        "--no-build",
        "--dry-run",
    ]);
    assert!(planned.result.ok());
    assert!(!output.path().join("Sample").exists());

    let published = project.run(&["project", "publish", &destination, "--no-build"]);
    assert!(published.result.ok());
    assert_eq!(number_at(&published.result.value, "files"), 2);
    assert_eq!(text_at(&published.result.value, "command"), "Publish");
    assert_eq!(number_at(&published.result.value, "warnings"), 0);
    assert!(output.path().join("Sample").is_file());
    assert!(output.path().join("assets.pak").is_file());
    let shipped = load_project(output.path());
    assert_eq!(shipped.asset_root, "assets.pak");
    assert_eq!(shipped.game_executable, "Sample");
    assert_eq!(shipped.startup_scene, "scenes/main.scene");

    let inside = project.run(&["project", "publish", "scenes/out", "--no-build"]);
    assert!(!inside.result.ok());
    assert_eq!(inside.result.error_key(), "publish_failed");
}

/// Refuses a project that names no game executable or has not built it.
#[test]
fn publish_needs_a_game() {
    let project = TempProject::new("publish-none");
    let output = TempDirectory::new("unpublished");
    let destination = output.path().to_string_lossy().into_owned();
    let unnamed = project.run(&["project", "publish", &destination, "--no-build"]);
    assert!(!unnamed.result.ok());
    assert_eq!(unnamed.result.error_key(), "no_game_executable");

    let settings = ProjectSettings {
        game_executable: "bin/game".to_owned(),
        ..load_project(project.root())
    };
    assert!(save_project(project.root(), &settings));
    let unbuilt = project.run(&["project", "publish", &destination, "--no-build"]);
    assert!(!unbuilt.result.ok());
    assert_eq!(unbuilt.result.error_key(), "not_built");
}
