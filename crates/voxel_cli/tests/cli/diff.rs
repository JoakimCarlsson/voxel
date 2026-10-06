//! Comparing documents and revisions, launch failures and session commands.

use voxel_cli::ops::process::run_git;
use voxel_cli::output::{ExitCode, Shape, Value};

use crate::common::{
    TempProject, address_of, contains, load_scene, number_at, save_scene, some, text_at,
};

/// The row of a diff or status table with the kind of change.
fn change_named<'a>(table: &'a Value, kind: &str) -> Option<&'a Value> {
    table.items().iter().find(|row| {
        row.find("change")
            .is_some_and(|found| found.as_text() == kind)
    })
}

/// Compares two scene files in both directions.
#[test]
fn document_diff() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);
    let child = address_of(project.sample().child);

    let copy = load_scene(&project.scene_path());
    save_scene(&copy, &project.root().join("scenes").join("before.scene"));

    assert!(
        project
            .run(&["entity", "rename", &child, "Renamed"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&["component", "set", &light, "voxel.point_light.range=9"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&["entity", "create", "scenes/main.scene", "--name", "Extra"])
            .result
            .ok()
    );

    let diff = project.run(&["diff", "scenes/before.scene", "scenes/main.scene"]);
    assert!(diff.result.ok());
    assert_eq!(diff.result.shape, Shape::Rows);
    assert!(change_named(&diff.result.value, "renamed").is_some());
    assert!(change_named(&diff.result.value, "added").is_some());
    let property = some(
        change_named(&diff.result.value, "property"),
        "a property change",
    );
    assert!(contains(&text_at(property, "detail"), "Range"));
    assert_eq!(text_at(property, "after"), "9.0");

    let reversed = project.run(&["diff", "scenes/main.scene", "scenes/before.scene"]);
    assert!(reversed.result.ok());
    assert!(change_named(&reversed.result.value, "removed").is_some());

    let same = project.run(&["diff", "scenes/main.scene", "scenes/main.scene"]);
    assert!(same.result.ok());
    assert!(same.result.value.items().is_empty());

    let missing = project.run(&["diff", "scenes/nothing.scene", "scenes/main.scene"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.error_key(), "no_such_document");
}

/// Compares a document with its committed revision, reports the status and
/// conflicts, and rejects an unknown revision.
#[test]
fn revision_diff() {
    let project = TempProject::standard();
    if !run_git(project.root(), &["init"]).ok() {
        let without = project.run(&["status"]);
        assert!(!without.result.ok());
        assert_eq!(without.result.error_key(), "no_git");
        return;
    }
    let _ = run_git(
        project.root(),
        &["config", "user.email", "test@example.com"],
    );
    let _ = run_git(project.root(), &["config", "user.name", "Test"]);
    assert!(run_git(project.root(), &["add", "-A"]).ok());
    assert!(run_git(project.root(), &["commit", "-m", "first", "--no-gpg-sign"]).ok());

    let child = address_of(project.sample().child);
    assert!(
        project
            .run(&["entity", "rename", &child, "Renamed"])
            .result
            .ok()
    );

    let diff = project.run(&["diff", "scenes/main.scene"]);
    assert!(diff.result.ok());
    assert!(change_named(&diff.result.value, "renamed").is_some());

    let status = project.run(&["status"]);
    assert!(status.result.ok());
    assert!(change_named(&status.result.value, "renamed").is_some());
    for row in status.result.value.items() {
        if text_at(row, "path") == "scenes/main.scene" {
            assert_eq!(text_at(row, "meta"), "paired");
        }
    }

    let conflicts = project.run(&["conflicts"]);
    assert!(conflicts.result.ok());
    assert!(conflicts.result.value.items().is_empty());

    let unknown = project.run(&["diff", "scenes/main.scene", "--revision", "nothing"]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.error_key(), "revision_unreadable");
}

/// Reports the reasons running, exporting, testing and building fail without a
/// game.
#[test]
fn launch_failures() {
    let project = TempProject::standard();

    let game = project.run(&["run"]);
    assert!(!game.result.ok());
    assert_eq!(game.result.error_key(), "no_game_executable");
    assert_eq!(game.result.code(), ExitCode::Operation);

    let exported = project.run(&["schema", "export"]);
    assert!(!exported.result.ok());
    assert_eq!(exported.result.error_key(), "no_game_executable");

    let shown = project.run(&["schema", "show"]);
    assert!(!shown.result.ok());
    assert_eq!(shown.result.error_key(), "no_schema");

    let compared = project.run(&["schema", "diff"]);
    assert!(!compared.result.ok());
    assert_eq!(compared.result.error_key(), "schema_stale");

    let tested = project.run(&["test"]);
    assert!(!tested.result.ok());
    assert_eq!(tested.result.error_key(), "no_cargo_project");

    let built = project.run(&["project", "build"]);
    assert!(!built.result.ok());
    assert_eq!(built.result.error_key(), "no_cargo_project");

    let planned = project.run(&["run", "--dry-run"]);
    assert!(!planned.result.ok());
}

/// Reports no sessions and refuses attached commands when no editor is open.
#[test]
fn sessions() {
    let project = TempProject::standard();

    let listed = project.run(&["session", "list"]);
    assert!(listed.result.ok());
    assert!(listed.result.value.items().is_empty());

    let status = project.run(&["session", "status"]);
    assert!(status.result.ok());
    assert_eq!(number_at(&status.result.value, "sessions"), 0);

    let attached = project.run(&["session", "attach"]);
    assert!(!attached.result.ok());
    assert_eq!(attached.result.code(), ExitCode::NoSession);
    assert_eq!(attached.result.error_key(), "no_session");

    let undone = project.run(&["undo"]);
    assert!(!undone.result.ok());
    assert_eq!(undone.result.code(), ExitCode::NoSession);

    let forwarded = project.run(&[
        "entity",
        "rename",
        &address_of(project.sample().child),
        "Nope",
        "--attach",
    ]);
    assert!(!forwarded.result.ok());
    assert_eq!(forwarded.result.code(), ExitCode::NoSession);
}
