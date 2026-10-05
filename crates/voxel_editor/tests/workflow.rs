//! The editor's workflow end to end, headless: a real `EditorApp` and
//! `Frontend` on an offscreen renderer, driven by synthetic window events.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "tests fail by panicking"
)]

mod common;

use std::path::Path;
use std::process::Command;

use common::*;
use voxel_authoring::document::DocumentKind;
use voxel_editor::app::actions::EditorAction;
use voxel_editor::app::console_log::LogLevel;
use voxel_editor::app::dialogs::SettingsMessage;
use voxel_editor::app::message::{DialogPurpose, Message};
use voxel_editor::app::settings::AccentColor;
use voxel_math::Vec3;
use voxel_project::BuildStep;
use voxel_window::{Event, EventKind, Modifiers, MouseButton, PhysicalKey};

/// Selecting through the hierarchy and editing through the inspector.
#[test]
fn select_edit_undo_redo_save() {
    let scratch = Scratch::new("edit");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    assert_eq!(rig.doc().history().depth(), 0);
    assert!(!rig.doc().modified());

    rig.click_text("Tile 1-2");
    let selected = rig.doc().selection().primary();
    assert_eq!(selected, rig.entity("Tile 1-2").id);

    let before = rig.entity("Tile 1-2").transform.origin.x;
    let value = rig.find_where("position x value", |text, rect| {
        text.starts_with("-38.4") && rect.top() < 250.0
    });
    let start = centre(value);
    rig.drag_begin(start, (start.0 + 40.0, start.1), 8);
    let during = rig.entity("Tile 1-2").transform.origin.x;
    assert!(during > before, "drag previews live: {during} vs {before}");
    assert_eq!(rig.depth(), 0, "no undo entry while dragging");
    rig.drag_end((start.0 + 40.0, start.1));
    assert_eq!(rig.depth(), 1, "one undo entry per drag");
    let after = rig.entity("Tile 1-2").transform.origin.x;
    assert!((after - during).abs() < 1e-4);
    assert!(rig.doc().modified());
    rig.snapshot(&rig_picture("dirty"));
    assert!(
        rig.texts()
            .iter()
            .any(|text| text == "main.scene*" || text.contains('*')),
        "dirty marker: {:?}",
        rig.texts()
    );

    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!(rig.depth(), 0);
    assert!((rig.entity("Tile 1-2").transform.origin.x - before).abs() < 1e-4);
    assert!(!rig.doc().modified());
    rig.key(PhysicalKey::Y, Modifiers::CONTROL);
    assert_eq!(rig.depth(), 1);
    assert!((rig.entity("Tile 1-2").transform.origin.x - after).abs() < 1e-4);
}

/// A typed value is one undo entry, the Edit menu undoes and redoes it, and
/// saving writes the file the next editor reads back equal.
#[test]
fn typed_value_menu_undo_save_reload() {
    let scratch = Scratch::new("typed");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let scene = project.join("scenes/main.scene");
    let original = std::fs::read_to_string(&scene).expect("scene");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    rig.click_text("Tile 1-2");

    let field = rig.find_where("position y value", |text, rect| {
        text == "-0.200" && rect.top() < 250.0
    });
    let at = centre(field);
    rig.click(at.0, at.1);
    rig.click(at.0, at.1);
    rig.key(PhysicalKey::A, Modifiers::CONTROL);
    rig.type_text("3.5");
    assert_eq!(rig.depth(), 0, "typing alone commits nothing");
    rig.key(PhysicalKey::Enter, 0);
    assert_eq!(rig.depth(), 1, "one undo entry for a typed value");
    assert!((rig.entity("Tile 1-2").transform.origin.y - 3.5).abs() < 1e-4);

    rig.click_text("Edit");
    rig.snapshot(&rig_picture("edit_menu"));
    rig.click_text("Undo");
    assert_eq!(rig.depth(), 0);
    assert!((rig.entity("Tile 1-2").transform.origin.y + 0.2).abs() < 1e-4);
    rig.click_text("Edit");
    rig.click_text("Redo");
    assert_eq!(rig.depth(), 1);
    assert!((rig.entity("Tile 1-2").transform.origin.y - 3.5).abs() < 1e-4);

    assert_eq!(std::fs::read_to_string(&scene).expect("scene"), original);
    assert!(rig.doc().modified());
    rig.key(PhysicalKey::S, Modifiers::CONTROL);
    assert!(!rig.doc().modified(), "saving clears the dirty marker");
    let saved = std::fs::read_to_string(&scene).expect("scene");
    assert_ne!(saved, original);
    assert_eq!(saved, rig.doc().text());
    rig.frames(2);
    assert!(!rig.texts().iter().any(|text| text.contains("main.scene *")));
    drop(rig);

    let reopened = Rig::open(&project, &scratch.0.join("config2"), false, (1600, 900));
    assert!((reopened.entity("Tile 1-2").transform.origin.y - 3.5).abs() < 1e-4);
    assert_eq!(reopened.doc().content().entities.len(), 140);
}

/// Dragging a gizmo handle previews live and commits one entry; clicking
/// picks; the camera navigates.
#[test]
fn viewport_gizmo_picking_and_camera() {
    let scratch = Scratch::new("viewport");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    rig.click_text("Tile 1-2");
    let before = rig.entity("Tile 1-2").transform.origin;
    let pivot = rig.pivot_of_selection();
    let draw = rig.gizmo_draw().expect("camera");
    let pixels = draw.pixels_per_meter(pivot);
    let start = draw
        .project(pivot + Vec3::new(0.6 * 90.0 / pixels, 0.0, 0.0))
        .expect("on screen");
    let end = draw
        .project(pivot + Vec3::new(1.2 * 90.0 / pixels, 0.0, 0.0))
        .expect("on screen");
    rig.move_to(start[0], start[1]);
    rig.drag_begin((start[0], start[1]), (end[0], end[1]), 6);
    assert!(
        rig.app.state.viewport.dragging_gizmo(),
        "the handle was grabbed"
    );
    let during = rig.entity("Tile 1-2").transform.origin;
    assert!(
        (during.x - before.x).abs() > 0.05,
        "live preview: {during:?} vs {before:?}"
    );
    assert!((during.y - before.y).abs() < 1e-3 && (during.z - before.z).abs() < 1e-3);
    assert_eq!(rig.depth(), 0, "a gizmo drag previews without history");
    rig.snapshot(&rig_picture("gizmo_drag"));
    rig.drag_end((end[0], end[1]));
    assert_eq!(rig.depth(), 1, "one entry per gizmo drag");
    assert!(!rig.app.state.viewport.dragging_gizmo());
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!(rig.depth(), 0);
    assert!((rig.entity("Tile 1-2").transform.origin.x - before.x).abs() < 1e-4);

    let area = rig.app.state.viewport.view().area;
    rig.click(area.right() - 150.0, area.top() + 60.0);
    assert!(
        rig.doc().selection().is_empty(),
        "clicking the sky clears the selection"
    );
    let target = rig.project(pivot).expect("pivot on screen");
    rig.click(target[0], target[1]);
    assert!(
        !rig.doc().selection().is_empty(),
        "clicking the scene picks"
    );
    assert_eq!(rig.depth(), 0, "picking is not an edit");

    let eye = rig.app.state.viewport.control().position();
    let middle = (area.left() + 400.0, area.top() + 300.0);
    rig.move_to(middle.0, middle.1);
    rig.button(middle.0, middle.1, MouseButton::Middle, true, 0);
    for step in 1..=5 {
        rig.move_to(middle.0 + 12.0 * step as f32, middle.1 + 4.0 * step as f32);
    }
    rig.button(
        middle.0 + 60.0,
        middle.1 + 20.0,
        MouseButton::Middle,
        false,
        0,
    );
    let orbited = rig.app.state.viewport.control().position();
    assert!((orbited - eye).length() > 0.1, "orbit moves the eye");
    let distance = rig.app.state.viewport.control().distance();
    rig.send(Event {
        kind: EventKind::MouseWheel,
        x: middle.0,
        y: middle.1,
        dy: 3.0,
        ..Event::default()
    });
    assert!(
        rig.app.state.viewport.control().distance() < distance,
        "the wheel dollies in"
    );
    assert_eq!(rig.depth(), 0, "the camera is not an edit");
}

/// Creating, reparenting by dragging in the hierarchy, and adding components
/// are one undo entry each.
#[test]
fn create_reparent_and_add_component() {
    let scratch = Scratch::new("hierarchy");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    let count = |rig: &Rig| rig.doc().content().entities.len();

    rig.click_text("Add");
    rig.click_text("Create Empty");
    assert_eq!(count(&rig), 141);
    assert_eq!(rig.depth(), 1);
    rig.key(PhysicalKey::Enter, 0);
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!(count(&rig), 140);
    assert_eq!(rig.depth(), 0);

    let floor = rig.entity("Floor").id;
    assert_eq!(rig.entity("Tile 1-5").parent, floor);
    let from = centre(rig.find("Tile 1-5"));
    let onto = centre(rig.find("Tile 1-1"));
    rig.drag(from, onto, 8);
    assert_eq!(
        rig.entity("Tile 1-5").parent,
        rig.entity("Tile 1-1").id,
        "dropping on a row makes the dragged node its child"
    );
    assert_eq!(rig.depth(), 1, "one entry for the reparent");
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!(rig.entity("Tile 1-5").parent, floor);
    assert_eq!(rig.depth(), 0);

    rig.click_text("Tile 1-2");
    let components = rig.entity("Tile 1-2").components.len();
    rig.click_text("Add Component");
    rig.click_text("Point Light");
    assert_eq!(rig.entity("Tile 1-2").components.len(), components + 1);
    assert_eq!(rig.depth(), 1, "adding a component is one entry");
    rig.snapshot(&rig_picture("add_component"));
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!(rig.entity("Tile 1-2").components.len(), components);
}

/// Every panel opens and draws, with a document of its kind.
#[test]
fn panels_render() {
    let scratch = Scratch::new("panels");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    for (kind, name, extension) in [
        ("Animation", "walk", "anim"),
        ("Audio Resource", "ambience", "audio"),
        ("Particle Effect", "spark", "particles"),
    ] {
        let create = rig.find_all("Create")[1];
        rig.click(create.left() + 5.0, create.top() + 5.0);
        rig.click_last_text(kind);
        rig.type_text(name);
        rig.key(PhysicalKey::Enter, 0);
        assert!(
            project.join(format!("{name}.{extension}")).exists(),
            "{kind} file is created"
        );
        assert!(
            rig.texts()
                .iter()
                .any(|text| text == &format!("{name}.{extension}")),
            "{:?}",
            rig.texts()
        );
        rig.snapshot(&rig_picture(&format!("panel_{name}")));
    }
    rig.click_text("Profiler");
    let capture = project.join("capture.vprof");
    let original = std::path::Path::new(&std::env::var("HOME").expect("HOME"))
        .join(SOURCE_PROJECT)
        .join(".voxel-editor/profile/123.vprof");
    std::fs::copy(original, &capture).expect("copy capture");
    rig.app.update(Message::DialogAnswered {
        purpose: DialogPurpose::OpenProfile,
        paths: vec![capture],
    });
    rig.frames(4);
    rig.snapshot(&rig_picture("panel_profiler"));
    rig.click_text("File");
    rig.click_text("New Interface");
    assert_eq!(rig.doc().kind(), DocumentKind::Ui);
    rig.click_text("Add");
    rig.click_text("Interface");
    rig.click_text("Panel");
    assert_eq!(rig.doc().content().entities.len(), 1);
    assert_eq!(rig.depth(), 1);
    rig.snapshot(&rig_picture("panel_ui"));
    rig.click_text("View");
    rig.click_text("Reset Layout");
    rig.snapshot(&rig_picture("panel_reset"));
}

/// The scene's particle emitters run while physics and animation stay still.
#[test]
fn particles_run_but_the_scene_stays_where_it_is() {
    let scratch = Scratch::new("inert");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let scene = project.join("scenes/main.scene");
    let text = std::fs::read_to_string(&scene).expect("scene");
    let anchor = text.find("effects/rain.particles").expect("rain emitter");
    let ratio = anchor + text[anchor..].find("amount_ratio").expect("amount ratio");
    let value = ratio + text[ratio..].find("\"value\": 0").expect("zero ratio");
    let enabled = format!(
        "{}\"value\": 1{}",
        &text[..value],
        &text[value + "\"value\": 0".len()..]
    );
    std::fs::write(&scene, enabled).expect("write scene");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    let crate_id = rig.entity("Crate A").id;
    let handle = rig
        .app
        .state
        .session
        .preview
        .entity_for(crate_id)
        .expect("realized");
    let before = rig.app.state.session.stage.entity_global_transform(handle);
    let area = rig.app.state.viewport.view().area;
    let fields = rig
        .app
        .state
        .session
        .stage
        .render_frame(voxel_render::frame::Extent {
            width: area.width() as u32,
            height: area.height() as u32,
        });
    assert!(
        !fields.particle_fields.is_empty(),
        "the weather field is in the frame"
    );
    drop(fields);
    let first = rig.pixels();
    rig.frames(45);
    let later = rig.pixels();
    let changed = first.iter().zip(&later).filter(|(a, b)| a != b).count();
    assert!(
        changed > 1000,
        "the particles move on their own: {changed} bytes differ"
    );
    let after = rig.app.state.session.stage.entity_global_transform(handle);
    assert_eq!(before.origin, after.origin, "a dynamic body does not fall");
    assert_eq!(rig.depth(), 0);
}

/// Settings and the dock arrangement come back after a restart.
#[test]
fn settings_and_layout_round_trip() {
    let scratch = Scratch::new("persist");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, true, (1600, 900));
    assert!(rig.app.state.context.settings.show_grid);
    rig.click_text("Grid");
    assert!(!rig.app.state.context.settings.show_grid);
    rig.click_text("View");
    rig.click_text("Hierarchy");
    rig.frames(2);
    assert!(!rig.texts().iter().any(|text| text == "Hierarchy"));
    rig.app.update(Message::Settings(SettingsMessage::Accent(
        AccentColor::Blue,
    )));
    rig.click_text("File");
    rig.click_text("Settings...");
    rig.snapshot(&rig_picture("settings_dialog"));
    rig.key(PhysicalKey::Escape, 0);
    rig.frames(3);
    assert!(config.join("editor.ini").exists());
    assert!(config.join("layout.json").exists());
    assert!(project.join(".voxel-editor").is_dir());
    drop(rig);

    let mut rig = Rig::open(Path::new(""), &config, true, (1600, 900));
    let settings = &rig.app.state.context.settings;
    assert!(!settings.show_grid);
    assert_eq!(settings.accent, AccentColor::Blue);
    assert!(!settings.show_hierarchy);
    assert_eq!(
        std::fs::canonicalize(&settings.last_project).expect("last project"),
        std::fs::canonicalize(&project).expect("project")
    );
    assert_eq!(
        rig.doc().content().entities.len(),
        140,
        "the last project opened"
    );
    assert!(!rig.texts().iter().any(|text| text == "Hierarchy"));
    rig.click_text("View");
    rig.click_text("Reset Layout");
    rig.frames(2);
    assert!(
        !rig.texts().iter().any(|text| text == "Hierarchy"),
        "reset keeps hidden panels hidden"
    );
    rig.click_text("View");
    rig.click_text("Hierarchy");
    rig.frames(2);
    assert!(rig.texts().iter().any(|text| text == "Hierarchy"));
}

/// Play refuses without a built game, Build then Play runs the stub, Stop ends
/// it, and its exit codes and output reach the console.
#[test]
fn build_play_stop_and_exit_codes() {
    let scratch = Scratch::new("play");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));

    rig.click_text("Project");
    rig.click_nth_text("Play", 1);
    assert!(console_has(
        &rig,
        "The game has not been built yet; use Build and Play"
    ));
    assert!(!rig.app.state.context.launcher.running());

    let binary = install_stub_game(&project);
    rig.click_text("Project");
    rig.click_nth_text("Play", 1);
    assert!(
        console_has(
            &rig,
            "The game schema does not match the built executable; use Build and Play"
        ),
        "plain Play refuses without an exported schema"
    );

    let build = project.join("build");
    let schema = build.join("voxel_schema.json");
    let steps = vec![
        BuildStep {
            executable: "sh".to_owned(),
            arguments: vec![
                "-c".to_owned(),
                "echo '[1/2] compiling'; echo '[2/2] linking'".to_owned(),
            ],
            working_directory: project.clone(),
            description: "Compiling".to_owned(),
            failure_message: "Building the project failed".to_owned(),
        },
        BuildStep {
            executable: binary.to_string_lossy().into_owned(),
            arguments: vec![
                "--voxel-export-schema".to_owned(),
                schema.to_string_lossy().into_owned(),
            ],
            working_directory: project.clone(),
            description: "Exporting schema".to_owned(),
            failure_message: "Exporting the game schema failed".to_owned(),
        },
    ];
    let context = &mut rig.app.state.context;
    assert!(
        context
            .builder
            .begin(steps, "materials", &mut context.console)
    );
    context.play_after_build = true;
    assert!(context.builder.running());
    wait_for(&mut rig, "the game to start after the build", |rig| {
        rig.app.state.context.launcher.running()
    });
    assert!(!rig.app.state.context.builder.running());
    assert!(
        rig.app.state.context.schema_matches_binary(),
        "the exported schema was loaded"
    );
    wait_for(&mut rig, "the game's output", |rig| {
        rig.app.state.context.console.lines().iter().any(|line| {
            line.level == LogLevel::Game && line.text.starts_with("stub game started: ")
        })
    });
    let started = rig
        .app
        .state
        .context
        .console
        .lines()
        .iter()
        .find(|line| line.text.starts_with("stub game started: "))
        .map(|line| line.text.clone())
        .expect("started line");
    assert!(started.contains("--scene scenes/main.scene"), "{started}");
    assert!(started.contains("--profile"), "{started}");
    wait_for(&mut rig, "the game's profile capture", |rig| {
        rig.app.state.context.launcher.profile().following()
    });
    rig.click_text("Profiler");
    wait_for(&mut rig, "live frames in the profiler", |rig| {
        rig.texts()
            .iter()
            .any(|text| text.starts_with("Live play.vprof, ") && !text.ends_with(" 0 frames"))
    });
    rig.snapshot(&rig_picture("play_profiler"));

    let pid: u32 = std::fs::read_to_string(build.join("game.pid"))
        .expect("pid file")
        .trim()
        .parse()
        .expect("pid");
    assert!(process_alive(pid));
    rig.click_text("Project");
    rig.click_nth_text("Stop", 1);
    wait_for(&mut rig, "the game to stop", |rig| {
        !rig.app.state.context.launcher.running()
    });
    assert!(!process_alive(pid), "Stop ended the process");
    assert!(console_has(&rig, "The game exited with code -9"));

    rig.app.state.context.project.game_arguments = "exit3".to_owned();
    rig.click_text("Add");
    rig.click_text("Create Empty");
    assert!(rig.doc().modified());
    let scene = project.join("scenes/main.scene");
    let before = std::fs::read_to_string(&scene).expect("scene");
    rig.key(PhysicalKey::F5, 0);
    assert!(!rig.doc().modified(), "Play saves first");
    assert_ne!(std::fs::read_to_string(&scene).expect("scene"), before);
    wait_for(&mut rig, "the game to exit", |rig| {
        console_has(rig, "The game exited with code 3")
    });
    assert!(console_has(&rig, "bye"));
    assert!(!rig.app.state.context.launcher.running());
}

/// The CLI attaches to the editor, its edit lands in the open document and the
/// undo stack, and turning attached sessions off refuses it.
#[test]
fn attached_cli_session() {
    let scratch = Scratch::new("attach");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    assert!(!rig.app.state.context.session.listening());
    let refused = run_cli(&mut rig, &project, &["session", "list"]);
    println!("list before: {refused:?}");

    rig.click_text("Project");
    rig.click_text("Allow attached sessions");
    assert!(rig.app.state.context.session.listening());
    assert!(project.join(".voxel-editor/session.json").exists());
    rig.frames(2);

    let (code, stdout, stderr) = run_cli(&mut rig, &project, &["session", "list"]);
    println!("list: {code} {stdout} {stderr}");
    assert_eq!(code, 0, "{stderr}");
    let tile = rig.entity("Tile 1-2");
    let address = format!("scenes/main.scene#{}", tile.id.to_text());
    let (code, stdout, stderr) = run_cli(
        &mut rig,
        &project,
        &[
            "entity",
            "transform",
            &address,
            "--position",
            "1,2,3",
            "--attach",
        ],
    );
    println!("transform: {code} {stdout} {stderr}");
    assert_eq!(code, 0, "{stdout} {stderr}");
    rig.frames(3);
    let moved = rig.entity("Tile 1-2").transform.origin;
    assert_eq!((moved.x, moved.y, moved.z), (1.0, 2.0, 3.0));
    assert_eq!(rig.depth(), 1, "one undo entry for the attached edit");
    assert!(
        rig.doc().modified(),
        "the document is left dirty for the human"
    );
    assert!(rig.app.state.context.session.served() > 0);
    let on_disk = std::fs::read_to_string(project.join("scenes/main.scene")).expect("scene");
    assert!(!on_disk.contains("\"y\": 2"), "the file is not written");

    let (code, stdout, _) = run_cli(&mut rig, &project, &["history", "--attach"]);
    println!("history: {code} {stdout}");
    assert_eq!(code, 0);
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert!((rig.entity("Tile 1-2").transform.origin.x - tile.transform.origin.x).abs() < 1e-4);
    rig.snapshot(&rig_picture("attached"));

    rig.click_text("Project");
    rig.click_text("Allow attached sessions");
    rig.frames(2);
    assert!(!rig.app.state.context.session.listening());
    assert!(!project.join(".voxel-editor/session.json").exists());
    let (code, _, stderr) = run_cli(
        &mut rig,
        &project,
        &[
            "entity",
            "transform",
            &address,
            "--position",
            "9,9,9",
            "--attach",
        ],
    );
    println!("refused: {code} {stderr}");
    assert_eq!(code, 7, "no running editor to attach to");
    assert_eq!(rig.depth(), 0);
    let _ = EditorAction::None;
}

/// The binary renders offscreen into a PNG and exits with success.
#[test]
fn an_offscreen_run_exits_with_success() {
    let scratch = Scratch::new("capture");
    let project = project_copy(&scratch);
    let picture = scratch.0.join("capture.png");
    let status = Command::new(env!("CARGO_BIN_EXE_voxel_editor"))
        .arg(&project)
        .args(["--capture"])
        .arg(&picture)
        .args(["--frames", "3", "--size", "800x450", "--select", "Tile 1-2"])
        .status()
        .expect("run the editor");
    assert_eq!(status.code(), Some(0));
    let bytes = std::fs::read(&picture).expect("picture");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(bytes.len() > 10_000);
    assert!(!project.join(".voxel-editor/session.json").exists());
}

/// Duplicate, delete, copy and paste through their shortcuts are one undo
/// entry each.
#[test]
fn clipboard_and_delete_shortcuts() {
    let scratch = Scratch::new("clipboard");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    let count = |rig: &Rig| rig.doc().content().entities.len();
    rig.click_text("Tile 1-2");
    rig.key(PhysicalKey::D, Modifiers::CONTROL);
    assert_eq!((count(&rig), rig.depth()), (141, 1));
    let area = rig.app.state.viewport.view().area;
    rig.move_to(area.right() - 150.0, area.top() + 60.0);
    rig.key(PhysicalKey::Delete, 0);
    assert_eq!((count(&rig), rig.depth()), (140, 2));
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    rig.key(PhysicalKey::Z, Modifiers::CONTROL);
    assert_eq!((count(&rig), rig.depth()), (140, 0));
    rig.click_text("Tile 1-3");
    rig.key(PhysicalKey::C, Modifiers::CONTROL);
    rig.key(PhysicalKey::V, Modifiers::CONTROL);
    assert_eq!((count(&rig), rig.depth()), (141, 1));
}
