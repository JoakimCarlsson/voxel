//! Shared harness of the editor's headless workflow tests: a real `EditorApp`
//! and `Frontend` on an offscreen renderer, driven by synthetic window events.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "tests fail by panicking"
)]
#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use voxel_editor::app::editor::EditorApp;
use voxel_editor::app::host::Frontend;
use voxel_editor::app::options::Options;
use voxel_editor::app::state::HostFacts;
use voxel_editor::viewport::gizmo_draw::{GizmoDraw, GizmoView};
use voxel_editor::viewport::target::node_pivot;
use voxel_gui::Rect;
use voxel_math::Vec3;
use voxel_window::{Event, EventKind, Modifiers, MouseButton, PhysicalKey};

/// The project every test works on a copy of.
pub const SOURCE_PROJECT: &str = "Documents/voxel/materials";

/// A directory under the repository's git-ignored `build/scratch`, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// A fresh empty directory named after the test.
    pub fn new(label: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../build/scratch/workflow")
            .join(format!("{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch directory");
        Self(path)
    }
}

impl Drop for Scratch {
    /// Removes the directory.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Copies a directory tree, leaving out build output and pictures.
pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create directory");
    for entry in std::fs::read_dir(from).expect("read directory").flatten() {
        let name = entry.file_name();
        let target = to.join(&name);
        let kind = entry.file_type().expect("file type");
        if kind.is_dir() {
            if name != "build" && name != ".voxel-editor" {
                copy_tree(&entry.path(), &target);
            }
        } else if kind.is_file() && !name.to_string_lossy().ends_with(".png") {
            std::fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// A copy of the materials project under a scratch directory.
pub fn project_copy(scratch: &Scratch) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).expect("HOME");
    let target = scratch.0.join("project");
    copy_tree(&home.join(SOURCE_PROJECT), &target);
    target
}

/// An editor and its frontend on an offscreen target.
pub struct Rig {
    /// The application.
    pub app: EditorApp,
    /// The renderer and toolkit.
    pub front: Frontend,
    /// The target size in pixels.
    pub size: (u32, u32),
    /// Where the synthetic pointer is.
    pub pointer: (f32, f32),
}

impl Rig {
    /// Opens `project` in an editor that keeps its configuration in `config`.
    pub fn open(project: &Path, config: &Path, persist: bool, size: (u32, u32)) -> Self {
        let options = Options {
            project: project.to_path_buf(),
            frames: 1,
            size,
            scale: 1.0,
            ..Options::default()
        };
        let mut app = EditorApp::in_directory(&options, persist, config);
        app.start(None);
        let mut front = Frontend::headless(size.0, size.1, 1.0, &app).expect("headless frontend");
        front.gui_mut().record_text(true);
        let mut rig = Self {
            app,
            front,
            size,
            pointer: (0.0, 0.0),
        };
        rig.frames(3);
        rig
    }

    /// One tick and one drawn frame.
    pub fn frame(&mut self) {
        self.app.tick(HostFacts::default());
        self.front.draw(&mut self.app, self.size, false);
        self.app.state.input.end_frame();
    }

    /// Several frames.
    pub fn frames(&mut self, count: u32) {
        for _ in 0..count {
            self.frame();
        }
    }

    /// Delivers an event, then draws a frame.
    pub fn send(&mut self, event: Event) {
        self.front.handle_event(&mut self.app, &event);
        self.frame();
    }

    /// Moves the pointer.
    pub fn move_to(&mut self, x: f32, y: f32) {
        let (dx, dy) = (x - self.pointer.0, y - self.pointer.1);
        self.pointer = (x, y);
        self.send(Event {
            kind: EventKind::PointerMoved,
            x,
            y,
            dx,
            dy,
            ..Event::default()
        });
    }

    /// Drags with the left button from one point to another in steps.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        self.drag_begin(from, to, steps);
        self.drag_end(to);
    }

    /// Presses at `from` and moves to `to` in steps, leaving the button down.
    pub fn drag_begin(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        self.move_to(from.0, from.1);
        self.button(from.0, from.1, MouseButton::Left, true, 0);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            self.move_to(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        }
    }

    /// Releases the left button at a point.
    pub fn drag_end(&mut self, at: (f32, f32)) {
        self.button(at.0, at.1, MouseButton::Left, false, 0);
    }

    /// Presses or releases a button at a point.
    pub fn button(&mut self, x: f32, y: f32, button: MouseButton, pressed: bool, modifiers: u32) {
        self.send(Event {
            kind: EventKind::MouseButton,
            x,
            y,
            button,
            pressed,
            modifiers: Modifiers(modifiers),
            ..Event::default()
        });
    }

    /// A left click.
    pub fn click(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.button(x, y, MouseButton::Left, true, 0);
        self.button(x, y, MouseButton::Left, false, 0);
    }

    /// Presses a key with modifiers and releases it.
    pub fn key(&mut self, key: PhysicalKey, modifiers: u32) {
        for pressed in [true, false] {
            self.send(Event {
                kind: EventKind::Key,
                key,
                pressed,
                modifiers: Modifiers(modifiers),
                ..Event::default()
            });
        }
    }

    /// Types text.
    pub fn type_text(&mut self, text: &str) {
        self.send(Event {
            kind: EventKind::Text,
            text: text.to_owned(),
            ..Event::default()
        });
    }

    /// The boxes of the visible text equal to `label`.
    pub fn find_all(&self, label: &str) -> Vec<Rect> {
        self.front
            .gui()
            .text_runs()
            .iter()
            .filter(|(text, _)| text == label)
            .map(|(_, rect)| *rect)
            .collect()
    }

    /// The box of the first visible text equal to `label`.
    pub fn find(&self, label: &str) -> Rect {
        self.find_all(label)
            .first()
            .copied()
            .unwrap_or_else(|| panic!("no text {label:?} on screen; have {:?}", self.texts()))
    }

    /// The box of the first visible text satisfying a predicate.
    pub fn find_where(&self, what: &str, wanted: impl Fn(&str, Rect) -> bool) -> Rect {
        self.front
            .gui()
            .text_runs()
            .iter()
            .find(|(text, rect)| wanted(text, *rect))
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("no text {what} on screen; have {:?}", self.texts()))
    }

    /// The current document.
    pub fn doc(&self) -> &voxel_authoring::document::Document {
        self.app
            .state
            .context
            .documents
            .current()
            .expect("document")
    }

    /// The entity of a name in the current document.
    pub fn entity(&self, name: &str) -> voxel_document::EntityRecord {
        self.doc()
            .content()
            .entities
            .iter()
            .find(|entity| entity.name == name)
            .cloned()
            .unwrap_or_else(|| panic!("no entity {name}"))
    }

    /// How many undo entries the current document has.
    pub fn depth(&self) -> usize {
        self.doc().history().depth()
    }

    /// The screen position of a point of the world under the editor camera.
    pub fn project(&mut self, world: Vec3) -> Option<[f32; 2]> {
        let draw = self.gizmo_draw()?;
        draw.project(world)
    }

    /// The projection the gizmos are drawn with.
    pub fn gizmo_draw(&mut self) -> Option<GizmoDraw> {
        let source = self.app.state.session.stage.current_camera_source()?;
        let view = self.app.state.viewport.view();
        Some(GizmoDraw::new(
            source,
            GizmoView {
                min: [view.area.left(), view.area.top()],
                size: [view.area.width(), view.area.height()],
                aspect: view.aspect,
            },
        ))
    }

    /// The pivot of the primary selected node.
    pub fn pivot_of_selection(&mut self) -> Vec3 {
        let context = &mut self.app.state.context;
        let node = context
            .documents
            .current()
            .expect("document")
            .selection()
            .primary();
        let library = context.assets.library_mut().expect("library");
        node_pivot(
            &context.registry,
            library,
            context.documents.current().expect("document"),
            node,
        )
    }

    /// Every visible text.
    pub fn texts(&self) -> Vec<String> {
        self.front
            .gui()
            .text_runs()
            .iter()
            .map(|(text, _)| text.clone())
            .collect()
    }

    /// Clicks the centre of a visible text.
    pub fn click_text(&mut self, label: &str) {
        let rect = self.find(label);
        self.click(
            rect.left() + rect.width() * 0.5,
            rect.top() + rect.height() * 0.5,
        );
    }

    /// Clicks the centre of the last visible text equal to `label`, which is
    /// the one in front when a popup repeats a name that is also on a panel.
    pub fn click_last_text(&mut self, label: &str) {
        let rect = self
            .find_all(label)
            .last()
            .copied()
            .unwrap_or_else(|| panic!("no text {label:?} on screen; have {:?}", self.texts()));
        self.click(
            rect.left() + rect.width() * 0.5,
            rect.top() + rect.height() * 0.5,
        );
    }

    /// Clicks the centre of the `index`th visible text equal to `label`.
    pub fn click_nth_text(&mut self, label: &str, index: usize) {
        let rect = self
            .find_all(label)
            .get(index)
            .copied()
            .unwrap_or_else(|| panic!("no text {label:?} #{index}; have {:?}", self.texts()));
        self.click(
            rect.left() + rect.width() * 0.5,
            rect.top() + rect.height() * 0.5,
        );
    }

    /// The pixels of the next frame, read back from the target.
    pub fn pixels(&mut self) -> Vec<u8> {
        self.app.tick(HostFacts::default());
        self.front.draw(&mut self.app, self.size, true);
        self.front
            .renderer()
            .capture()
            .map(|capture| capture.pixels.clone())
            .expect("capture")
    }

    /// Writes the next frame to a PNG when pictures are asked for.
    pub fn snapshot(&mut self, path: &Option<PathBuf>) {
        let Some(path) = path else {
            return;
        };
        self.app.tick(HostFacts::default());
        self.front.draw(&mut self.app, self.size, true);
        self.front.write_capture(path).expect("capture");
    }
}

/// Centre of a rectangle.
pub fn centre(rect: Rect) -> (f32, f32) {
    (
        rect.left() + rect.width() * 0.5,
        rect.top() + rect.height() * 0.5,
    )
}

/// Where a snapshot of this name is written: in the directory named by
/// `VOXEL_TEST_PICTURES`, or nowhere when that is not set.
pub fn rig_picture(name: &str) -> Option<PathBuf> {
    std::env::var_os("VOXEL_TEST_PICTURES")
        .map(|directory| PathBuf::from(directory).join(format!("{name}.png")))
}

/// Waits for a condition, ticking the editor meanwhile.
pub fn wait_for(rig: &mut Rig, what: &str, mut done: impl FnMut(&mut Rig) -> bool) {
    for _ in 0..400 {
        rig.frame();
        if done(rig) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

/// The text of the stub game: it prints its arguments, writes its process id,
/// copies a profile capture when asked and then runs or exits with a code.
pub const STUB_GAME: &str = r#"#!/bin/sh
here=$(dirname "$0")
case "$1" in
  --voxel-export-schema) cp "$here/schema.template" "$2"; exit 0 ;;
esac
echo "stub game started: $*"
echo "$$" > "$here/game.pid"
previous=""
mode=run
for argument in "$@"; do
  [ "$previous" = "--profile" ] && mkdir -p "$(dirname "$argument")" && cp "$here/sample.vprof" "$argument"
  [ "$argument" = "exit3" ] && mode=exit3
  previous="$argument"
done
if [ "$mode" = "exit3" ]; then
  echo "bye"
  exit 3
fi
exec sleep 600
"#;

/// Writes the stub game, its schema template and a profile capture into the
/// project's build directory; returns the game's path.
pub fn install_stub_game(project: &Path) -> PathBuf {
    let build = project.join("build");
    std::fs::create_dir_all(&build).expect("build directory");
    let binary = build.join("materials");
    std::fs::write(&binary, STUB_GAME).expect("stub game");
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let identity = voxel_document::executable_identity(&binary);
    std::fs::write(
        build.join("schema.template"),
        format!(
            r#"{{"format":"voxel.game_schema","protocol_version":1,"build_id":"{identity}","fingerprint":"1","types":[]}}"#
        ),
    )
    .expect("schema template");
    let capture = Path::new(&std::env::var("HOME").expect("HOME"))
        .join(SOURCE_PROJECT)
        .join(".voxel-editor/profile/123.vprof");
    std::fs::copy(capture, build.join("sample.vprof")).expect("sample capture");
    binary
}

/// Whether the console holds a line with this text.
pub fn console_has(rig: &Rig, text: &str) -> bool {
    rig.app
        .state
        .context
        .console
        .lines()
        .iter()
        .any(|line| line.text == text)
}

/// Whether a process with this id is alive.
pub fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|stat| !stat.contains(") Z"))
            .unwrap_or(false)
}

/// Runs the `voxel` command line while the editor keeps ticking, returning its
/// exit code, stdout and stderr.
pub fn run_cli(rig: &mut Rig, project: &Path, arguments: &[&str]) -> (i32, String, String) {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/voxel");
    assert!(
        binary.exists(),
        "build the CLI first: cargo build -p voxel_cli"
    );
    let mut child = Command::new(binary)
        .args(arguments)
        .current_dir(project)
        .env("VOXEL_NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn the CLI");
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        rig.frame();
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        assert!(Instant::now() < deadline, "the CLI did not finish");
        std::thread::sleep(Duration::from_millis(10));
    };
    let output = child.wait_with_output().expect("output");
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}
