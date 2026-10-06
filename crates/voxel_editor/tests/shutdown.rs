//! Teardown: dropping the editor stops the game it launched, the attached
//! session and every thread it started. This file holds one test so that the
//! thread count of the process is the editor's alone.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "tests fail by panicking"
)]

mod common;

use std::net::TcpStream;
use std::process::Command;
use std::time::{Duration, Instant};

use common::*;
use voxel_editor::app::actions::EditorAction;
use voxel_editor::app::message::Message;
use voxel_window::PhysicalKey;

/// How many threads this process has.
fn thread_count() -> usize {
    std::fs::read_dir("/proc/self/task").map_or(0, Iterator::count)
}

/// Waits until a condition holds or the time is up.
fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Dropping the application and its frontend ends the game process, closes the
/// session server and joins every thread they started.
#[test]
fn dropping_the_editor_tears_everything_down() {
    let scratch = Scratch::new("shutdown");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let baseline = thread_count();

    let mut rig = Rig::open(&project, &config, false, (1280, 720));
    let binary = install_stub_game(&project);
    let schema = project.join("build/voxel_schema.json");
    let exported = Command::new(&binary)
        .arg("--voxel-export-schema")
        .arg(&schema)
        .status()
        .expect("export the schema");
    assert!(exported.success());
    rig.app.state.context.refresh_schema(true);
    rig.click_text("Project");
    rig.click_text("Allow attached sessions");
    assert!(rig.app.state.context.session.listening());
    let port = rig.app.state.context.session.port();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
    rig.app.update(Message::action(EditorAction::PlayGame));
    wait_for(&mut rig, "the game to run", |rig| {
        rig.app.state.context.launcher.running() && project.join("build/game.pid").exists()
    });
    let pid: u32 = std::fs::read_to_string(project.join("build/game.pid"))
        .expect("pid file")
        .trim()
        .parse()
        .expect("pid");
    assert!(process_alive(pid));
    assert!(thread_count() > baseline, "the editor started threads");
    rig.key(PhysicalKey::Escape, 0);

    drop(rig);

    eventually("the game process to end", || !process_alive(pid));
    eventually("the session port to close", || {
        TcpStream::connect(("127.0.0.1", port)).is_err()
    });
    assert!(!project.join(".voxel-editor/session.json").exists());
    eventually("the threads to end", || thread_count() <= baseline);
}
