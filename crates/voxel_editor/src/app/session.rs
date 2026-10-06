//! The editor's side of the attached-session protocol: a wrapper over the
//! authoring session server that reports what it did to the console.

use std::path::Path;

use voxel_authoring::document::DocumentList;
use voxel_authoring::session::{ServerEvents, SessionServer};

use super::console_log::ConsoleLog;

/// What a poll of the session server did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionPoll {
    /// Whether an attached client asked to bring the editor window forward.
    pub raise_window: bool,
    /// Whether at least one request was answered.
    pub served: bool,
}

/// Routes the server's events to the console and remembers a raise request.
struct ConsoleEvents<'a> {
    /// The console that receives messages.
    console: &'a mut ConsoleLog,
    /// Whether the window should be raised.
    raise_window: bool,
}

impl ServerEvents for ConsoleEvents<'_> {
    /// Remembers that the window should be raised.
    fn raise_window(&mut self) {
        self.raise_window = true;
    }

    /// Reports an informational message.
    fn info(&mut self, message: &str) {
        self.console.info(message);
    }

    /// Reports a warning.
    fn warning(&mut self, message: &str) {
        self.console.warning(message);
    }
}

/// A loopback server that lets the command line attach to the editor and edit
/// its open documents.
#[derive(Debug, Default)]
pub struct AttachedSession {
    /// The server, which lives in `voxel_authoring`.
    server: SessionServer,
}

impl AttachedSession {
    /// Creates a stopped session.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts listening and publishes the session file for the project; returns
    /// whether a client asked to raise the window meanwhile.
    pub fn start(&mut self, root: &Path, console: &mut ConsoleLog) -> bool {
        let mut events = ConsoleEvents {
            console,
            raise_window: false,
        };
        self.server.start(root, &mut events);
        events.raise_window
    }

    /// Stops listening and removes the session file.
    pub fn stop(&mut self) {
        self.server.stop();
    }

    /// Sets whether attached edits are accepted.
    pub fn set_allowed(&mut self, allowed: bool) {
        self.server.set_allowed(allowed);
    }

    /// Whether attached edits are accepted.
    pub const fn allowed(&self) -> bool {
        self.server.allowed()
    }

    /// Whether the server is listening.
    pub const fn listening(&self) -> bool {
        self.server.listening()
    }

    /// The listening port, 0 when not listening.
    pub fn port(&self) -> u16 {
        self.server.port()
    }

    /// The session name published to clients.
    pub fn name(&self) -> &str {
        self.server.name()
    }

    /// The number of requests served so far.
    pub const fn served(&self) -> usize {
        self.server.served()
    }

    /// Accepts pending connections and answers the requests they carry; call
    /// once per frame.
    pub fn poll(
        &mut self,
        documents: &mut DocumentList,
        asset_root: &Path,
        console: &mut ConsoleLog,
    ) -> SessionPoll {
        if !self.server.listening() {
            return SessionPoll::default();
        }
        let before = self.server.served();
        let mut events = ConsoleEvents {
            console,
            raise_window: false,
        };
        self.server.poll(documents, asset_root, &mut events);
        SessionPoll {
            raise_window: events.raise_window,
            served: self.server.served() != before,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::thread;
    use std::time::Duration;

    use voxel_authoring::document::make_entity;
    use voxel_authoring::document::nodes::node_name;
    use voxel_authoring::session::{Reply, Request, ask_session, find_sessions};
    use voxel_document::{Guid, ProjectSettings, SceneAsset, write_scene_text};

    use super::*;
    use crate::testing::ScratchDirectory;

    /// A project directory with one scene of one entity.
    struct Fixture {
        /// Owns the directory.
        directory: ScratchDirectory,
        /// The entity in the scene.
        entity: Guid,
        /// The scene's contents.
        asset: SceneAsset,
    }

    impl Fixture {
        /// Writes the project and its scene.
        fn new() -> Self {
            let directory = ScratchDirectory::new("session");
            let root = directory.path();
            std::fs::create_dir_all(root.join("scenes")).expect("create scenes");
            let settings = ProjectSettings {
                name: "Session".to_owned(),
                asset_root: ".".to_owned(),
                ..ProjectSettings::default()
            };
            assert!(voxel_project::save_project(root, &settings));
            let entity = make_entity("Root");
            let id = entity.id;
            let mut asset = SceneAsset::default();
            asset.content.entities.push(entity);
            std::fs::write(root.join("scenes/main.scene"), write_scene_text(&asset))
                .expect("write scene");
            Self {
                directory,
                entity: id,
                asset,
            }
        }

        /// The project root.
        fn root(&self) -> PathBuf {
            self.directory.path().to_path_buf()
        }
    }

    /// A server with the documents and console it answers against.
    struct Harness {
        /// The project on disk.
        fixture: Fixture,
        /// The session under test.
        session: AttachedSession,
        /// The open documents.
        documents: DocumentList,
        /// The console.
        console: ConsoleLog,
    }

    impl Harness {
        /// Starts a session on a fresh project.
        fn start() -> Self {
            let fixture = Fixture::new();
            let mut console = ConsoleLog::default();
            let mut session = AttachedSession::new();
            assert!(!session.start(&fixture.root(), &mut console));
            Self {
                fixture,
                session,
                documents: DocumentList::default(),
                console,
            }
        }

        /// Sends a request from a thread while polling the server on this one.
        fn send(&mut self, request: Request) -> Reply {
            let entry = find_sessions(&self.fixture.root())
                .pop()
                .expect("session entry");
            let client = thread::spawn(move || ask_session(&entry, &request));
            while !client.is_finished() {
                self.session
                    .poll(&mut self.documents, &self.fixture.root(), &mut self.console);
                thread::sleep(Duration::from_millis(1));
            }
            client.join().expect("client thread")
        }
    }

    /// An attached client reads, edits, undoes and is refused when not allowed.
    #[test]
    fn serves_attached_requests() {
        let mut harness = Harness::start();
        let session_file = harness
            .fixture
            .root()
            .join(".voxel-editor")
            .join("session.json");
        assert!(harness.session.listening());
        assert_ne!(harness.session.port(), 0);
        let published = std::fs::read_to_string(&session_file).expect("session file");
        assert!(published.contains(&format!("\"port\":{}", harness.session.port())));

        let hello = harness.send(Request::Hello);
        assert!(hello.ok);
        assert!(hello.value.find("name").is_some());

        let fetched = harness.send(Request::Document {
            path: "scenes/main.scene".to_owned(),
        });
        assert!(fetched.ok);
        assert_eq!(
            fetched.value.find("kind").and_then(|kind| kind.as_str()),
            Some("scene")
        );

        let mut edited = harness.fixture.asset.clone();
        edited.content.entities[0].name = "Renamed by an agent".to_owned();
        let apply = Request::apply("scenes/main.scene", "Rename", &write_scene_text(&edited));
        assert!(harness.send(apply).ok);
        assert!(harness.send(Request::Focus).ok);
        assert!(harness.send(Request::History).ok);

        assert!(harness.send(Request::Undo).ok);
        assert!(harness.send(Request::Redo).ok);
        assert!(!harness.send(Request::Redo).ok);
        let missing = Request::Document {
            path: "scenes/nothing.scene".to_owned(),
        };
        assert!(!harness.send(missing).ok);
        assert!(!harness.send(Request::Other("evaluate".to_owned())).ok);

        harness.session.set_allowed(false);
        assert!(!harness.send(Request::Hello).ok);
        assert!(harness.session.served() > 0);

        let document = harness.documents.current().expect("current document");
        assert_eq!(
            node_name(document.content(), harness.fixture.entity),
            "Renamed by an agent"
        );
        assert!(document.modified());
        assert_eq!(document.history().undo_name(), "Rename");

        harness.session.stop();
        assert!(!harness.session.listening());
        assert!(!session_file.exists());
    }

    /// A raise request from a client surfaces from the poll.
    #[test]
    fn reports_raise_requests() {
        let mut harness = Harness::start();
        let entry = find_sessions(&harness.fixture.root())
            .pop()
            .expect("session entry");
        let client = thread::spawn(move || ask_session(&entry, &Request::Focus));
        let mut raised = false;
        while !client.is_finished() {
            raised |= harness
                .session
                .poll(
                    &mut harness.documents,
                    &harness.fixture.root(),
                    &mut harness.console,
                )
                .raise_window;
            thread::sleep(Duration::from_millis(1));
        }
        assert!(client.join().expect("client thread").ok);
        assert!(raised);
    }
}
