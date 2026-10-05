//! Commands sent to a running editor, served by a stub editor on a thread.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use voxel_authoring::document::nodes::node_name;
use voxel_authoring::session::{
    Listener, Request, SessionInfo, accept, refuse, remove_session, to_line, write_session,
};
use voxel_cli::output::ExitCode;
use voxel_document::{Value, parse_json, read_scene_text, write_scene_text};

use crate::common::{TempProject, address_of, flag_at, load_scene, some, text_at};

/// What the stub editor has been told.
#[derive(Default)]
struct StubState {
    /// The document text the stub serves and replaces.
    text: String,
    /// The label of the last applied edit.
    label: String,
}

/// An editor that answers the session protocol on a loopback port.
struct StubEditor {
    /// The project whose session file announces the stub.
    root: std::path::PathBuf,
    /// The served document and the last label.
    state: Arc<Mutex<StubState>>,
    /// Whether the serving thread keeps running.
    running: Arc<AtomicBool>,
    /// Whether every request is refused.
    refusing: Arc<AtomicBool>,
    /// How many undo requests arrived.
    undos: Arc<AtomicUsize>,
    /// The serving thread.
    worker: Option<JoinHandle<()>>,
}

/// The reply to one request, or a refusal.
fn answer(request: &Request, state: &Mutex<StubState>, undos: &AtomicUsize) -> Value {
    let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
    let mut result = Value::object();
    match request {
        Request::Hello => {
            result.set("name", Value::text("stub"));
            result.set("documents", Value::Array(Vec::new()));
        }
        Request::Document { .. } => {
            result.set("text", Value::text(guard.text.as_str()));
        }
        Request::Apply { label, text, .. } => {
            if !text.is_empty() {
                guard.text.clone_from(text);
            }
            guard.label.clone_from(label);
            result.set("path", Value::text("scenes/main.scene"));
        }
        Request::Undo => {
            undos.fetch_add(1, Ordering::SeqCst);
            result.set("entry", Value::text("Rename"));
        }
        other => {
            return refuse(format!("this editor does not answer {}", other.name()));
        }
    }
    accept(result)
}

impl StubEditor {
    /// Starts serving a document and announces the stub in the project.
    fn start(root: &Path, text: String) -> Option<Self> {
        let listener = Listener::listen().ok()?;
        let info = SessionInfo {
            name: "stub".to_owned(),
            pid: u64::from(std::process::id()),
            port: listener.port(),
            project: root.to_string_lossy().into_owned(),
        };
        if !write_session(root, &info) {
            return None;
        }
        let state = Arc::new(Mutex::new(StubState {
            text,
            label: String::new(),
        }));
        let running = Arc::new(AtomicBool::new(true));
        let refusing = Arc::new(AtomicBool::new(false));
        let undos = Arc::new(AtomicUsize::new(0));
        let worker = {
            let state = Arc::clone(&state);
            let running = Arc::clone(&running);
            let refusing = Arc::clone(&refusing);
            let undos = Arc::clone(&undos);
            thread::spawn(move || {
                while running.load(Ordering::SeqCst) {
                    let Some(mut client) = listener.accept() else {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    let Ok(line) = client.read_line() else {
                        continue;
                    };
                    let reply = match parse_json(&line) {
                        Ok(_) if refusing.load(Ordering::SeqCst) => refuse("refused"),
                        Ok(value) => answer(&Request::from_value(&value), &state, &undos),
                        Err(_) => refuse("refused"),
                    };
                    let _ = client.send_line(&to_line(&reply));
                }
            })
        };
        Some(Self {
            root: root.to_path_buf(),
            state,
            running,
            refusing,
            undos,
            worker: Some(worker),
        })
    }

    /// The label of the last applied edit.
    fn applied_label(&self) -> String {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .label
            .clone()
    }

    /// The document the stub currently holds.
    fn document(&self) -> String {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .text
            .clone()
    }

    /// How many undo requests arrived.
    fn undos(&self) -> usize {
        self.undos.load(Ordering::SeqCst)
    }

    /// Makes the stub refuse every request from now on.
    fn refuse_everything(&self) {
        self.refusing.store(true, Ordering::SeqCst);
    }
}

impl Drop for StubEditor {
    /// Stops the thread and removes the session announcement.
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        remove_session(&self.root);
    }
}

/// Sends edits, reads, undo and refused commands to an attached editor.
#[test]
fn attached_session() {
    let project = TempProject::standard();
    let original = load_scene(&project.scene_path());
    let editor = some(
        StubEditor::start(project.root(), write_scene_text(&original)),
        "the stub editor to start",
    );

    let listed = project.run(&["session", "list"]);
    assert!(listed.result.ok());
    assert_eq!(listed.result.value.items().len(), 1);

    let attached = project.run(&["session", "attach"]);
    assert!(attached.result.ok());
    assert_eq!(text_at(&attached.result.value, "name"), "stub");

    let status = project.run(&["session", "status"]);
    assert!(status.result.ok());
    assert!(flag_at(&status.result.value, "reachable"));

    let child = address_of(project.sample().child);
    let renamed = project.run(&["entity", "rename", &child, "From the CLI", "--attach"]);
    assert!(renamed.result.ok());
    assert_eq!(editor.applied_label(), "Rename");

    let in_editor = some(
        read_scene_text(&editor.document()).ok(),
        "the editor document to parse",
    );
    assert_eq!(
        node_name(&in_editor.content, project.sample().child),
        "From the CLI"
    );
    assert_eq!(
        node_name(
            &load_scene(&project.scene_path()).content,
            project.sample().child
        ),
        "Child"
    );

    let shown = project.run(&["scene", "show", &child, "--attach"]);
    assert!(shown.result.ok());
    assert_eq!(text_at(&shown.result.value, "name"), "From the CLI");

    let light = address_of(project.sample().light);
    let sounded = project.run(&["component", "add", &light, "voxel.audio_source", "--attach"]);
    assert!(sounded.result.ok());
    assert_eq!(editor.applied_label(), "Add Component");
    let sounding = some(
        read_scene_text(&editor.document()).ok(),
        "the editor document to parse",
    );
    let emitter = some(
        sounding.content.find_entity(project.sample().light),
        "the light in the editor",
    );
    assert!(emitter.find_component("voxel.audio_source").is_some());
    let saved = load_scene(&project.scene_path());
    let on_disk = some(
        saved.content.find_entity(project.sample().light),
        "the light on disk",
    );
    assert!(on_disk.find_component("voxel.audio_source").is_none());

    let undone = project.run(&["undo"]);
    assert!(undone.result.ok());
    assert_eq!(editor.undos(), 1);

    let unsupported = project.run(&["history"]);
    assert!(!unsupported.result.ok());
    assert_eq!(unsupported.result.code(), ExitCode::NoSession);
    assert_eq!(unsupported.result.error_key(), "session_refused");

    editor.refuse_everything();
    let refused = project.run(&["entity", "rename", &child, "Nope", "--attach"]);
    assert!(!refused.result.ok());
    assert_eq!(refused.result.code(), ExitCode::NoSession);
    assert_eq!(
        node_name(
            &load_scene(&project.scene_path()).content,
            project.sample().child
        ),
        "Child"
    );
}
