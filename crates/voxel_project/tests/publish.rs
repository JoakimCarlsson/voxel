//! Publishing a project: which assets are chosen, what is written, what a
//! second publish replaces, and the destinations that are refused.

use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::{AssetMeta, AudioPolicy, Guid, ProjectSettings, save_asset_meta};
use voxel_project::{load_project, publish_project, publish_steps, published_files};

/// A project directory under the cargo target directory, removed when dropped.
struct Fixture {
    /// The directory holding the project and the publish destinations.
    directory: PathBuf,
}

/// The identity the fixture gives its tree model.
const TREE: Guid = Guid { high: 1, low: 2 };

/// The identity the fixture gives its lamp prefab.
const LAMP: Guid = Guid { high: 3, low: 4 };

impl Fixture {
    /// Creates a project with a built game and these assets: a main scene
    /// that refers to a lamp prefab, which refers to a tree model; a second
    /// scene that refers to an asset that does not exist; a rock model and a
    /// music file nothing refers to; a text file; and a model inside an
    /// ignored directory.
    fn new(label: &str) -> Self {
        let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("voxel-publish-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let fixture = Self { directory };
        fixture.write("project/target/release/game", "release binary");
        fixture.write("project/target/debug/game", "debug binary");
        fixture.write(
            "project/scenes/main.scene",
            &format!(
                r#"{{"entities":[{{"prefab":{{"asset":"{}","path":"prefabs/lamp.prefab"}}}}]}}"#,
                LAMP.to_text()
            ),
        );
        fixture.write(
            "project/scenes/other.scene",
            r#"{"model":{"asset":"000000000000000a000000000000000b","path":"vox/gone.vox"}}"#,
        );
        fixture.write(
            "project/prefabs/lamp.prefab",
            &format!(
                r#"{{"components":[{{"asset":{{"asset":"{}","path":"moved/tree.vox"}}}}]}}"#,
                TREE.to_text()
            ),
        );
        fixture.write("project/vox/tree.vox", "tree");
        fixture.write("project/vox/rock.vox", "rock");
        fixture.write("project/audio/music.wav", "music");
        fixture.write("project/notes.txt", "notes");
        fixture.write("project/target/stale.vox", "stale");
        fixture.identify("project/prefabs/lamp.prefab", LAMP);
        fixture.identify("project/vox/tree.vox", TREE);
        fixture
    }

    /// The project root.
    fn root(&self) -> PathBuf {
        self.directory.join("project")
    }

    /// A path below the fixture directory.
    fn path(&self, relative: &str) -> PathBuf {
        self.directory.join(relative)
    }

    /// Writes a file below the fixture directory, creating its directory.
    fn write(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        assert!(fs::write(&path, text).is_ok(), "writing {relative}");
    }

    /// Writes the sidecar that gives an asset its identity.
    fn identify(&self, relative: &str, id: Guid) {
        let meta = AssetMeta {
            id,
            audio_policy: AudioPolicy::Automatic,
        };
        assert!(save_asset_meta(&self.path(relative), &meta, false).is_ok());
    }

    /// The settings of the project: it ships the main scene alone.
    fn settings() -> ProjectSettings {
        ProjectSettings {
            name: "My Game".to_owned(),
            game_executable: "target/release/game".to_owned(),
            startup_scene: "scenes/main.scene".to_owned(),
            publish_scenes: vec!["scenes/main.scene".to_owned()],
            ..ProjectSettings::default()
        }
    }
}

impl Drop for Fixture {
    /// Removes the directory and everything in it.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn ships_the_listed_scenes_and_what_they_refer_to() {
    let fixture = Fixture::new("chosen");
    let content = published_files(&fixture.root(), &Fixture::settings());
    assert_eq!(
        content.files,
        [
            "prefabs/lamp.prefab",
            "prefabs/lamp.prefab.meta",
            "scenes/main.scene",
            "vox/tree.vox",
            "vox/tree.vox.meta",
        ]
    );
    assert!(content.warnings.is_empty(), "{:?}", content.warnings);
}

#[test]
fn ships_every_scene_without_a_list_and_warns_of_what_is_missing() {
    let fixture = Fixture::new("every");
    let settings = ProjectSettings {
        publish_scenes: Vec::new(),
        ..Fixture::settings()
    };
    let content = published_files(&fixture.root(), &settings);
    assert!(content.files.contains(&"scenes/other.scene".to_owned()));
    assert!(!content.files.contains(&"vox/rock.vox".to_owned()));
    assert_eq!(
        content.warnings,
        ["scenes/other.scene refers to vox/gone.vox, which is not in the project"]
    );
}

#[test]
fn ships_included_files_and_folders() {
    let fixture = Fixture::new("include");
    let settings = ProjectSettings {
        publish_include: vec![
            "audio".to_owned(),
            "vox/rock.vox".to_owned(),
            "absent".to_owned(),
        ],
        ..Fixture::settings()
    };
    let content = published_files(&fixture.root(), &settings);
    assert!(content.files.contains(&"audio/music.wav".to_owned()));
    assert!(content.files.contains(&"vox/rock.vox".to_owned()));
    assert!(!content.files.contains(&"notes.txt".to_owned()));
    assert!(!content.files.iter().any(|path| path.starts_with("target")));
    assert_eq!(
        content.warnings,
        ["absent is included but matches no asset"]
    );
}

#[test]
fn publishes_the_game_its_pack_and_its_settings() {
    let fixture = Fixture::new("write");
    let destination = fixture.path("out");
    let published = publish_project(&fixture.root(), &Fixture::settings(), &destination, false);
    let Ok(published) = published else {
        panic!("publishing failed: {published:?}");
    };
    assert_eq!(published.files, 5);
    assert_eq!(published.executable, destination.join("My Game"));
    assert_eq!(
        fs::read_to_string(destination.join("My Game"))
            .ok()
            .as_deref(),
        Some("release binary")
    );
    let pack = fs::read(destination.join("assets.pak")).unwrap_or_default();
    assert!(pack.starts_with(b"VOXELPAK"));
    assert!(pack.windows(4).any(|bytes| bytes == b"tree"));
    assert!(!pack.windows(4).any(|bytes| bytes == b"rock"));
    let mut written: Vec<String> = fs::read_dir(&destination)
        .map(|listing| {
            listing
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    written.sort();
    assert_eq!(written, ["My Game", "assets.pak", "project.voxel"]);

    let shipped = load_project(&destination);
    assert_eq!(shipped.asset_root, "assets.pak");
    assert_eq!(shipped.game_executable, "My Game");
    assert_eq!(shipped.startup_scene, "scenes/main.scene");
    assert_eq!(shipped.name, "My Game");
    assert_eq!(shipped.version, "0.1.0");
    assert!(shipped.publish_scenes.is_empty());
}

#[test]
fn publishing_again_replaces_the_game_under_its_new_name() {
    let fixture = Fixture::new("again");
    let destination = fixture.path("out");
    let root = fixture.root();
    assert!(publish_project(&root, &Fixture::settings(), &destination, false).is_ok());
    let renamed = ProjectSettings {
        name: "Renamed: 2".to_owned(),
        ..Fixture::settings()
    };
    let again = publish_project(&root, &renamed, &destination, false);
    assert_eq!(
        again.map(|published| published.executable),
        Ok(destination.join("Renamed_ 2"))
    );
    assert!(!destination.join("My Game").exists());
    assert!(destination.join("assets.pak").is_file());
}

#[test]
fn a_debug_publish_ships_the_debug_build_and_exports_no_schema() {
    let fixture = Fixture::new("debug");
    let destination = fixture.path("out");
    let root = fixture.root();
    let settings = Fixture::settings();
    assert!(publish_project(&root, &settings, &destination, true).is_ok());
    assert_eq!(
        fs::read_to_string(destination.join("My Game"))
            .ok()
            .as_deref(),
        Some("debug binary")
    );
    let steps = publish_steps(&root, &settings, true);
    assert_eq!(steps.len(), 1);
    assert!(!steps[0].arguments.contains(&"--release".to_owned()));
    assert_eq!(publish_steps(&root, &settings, false).len(), 2);

    let elsewhere = ProjectSettings {
        game_executable: "bin/game".to_owned(),
        ..settings
    };
    assert!(publish_project(&root, &elsewhere, &fixture.path("other"), true).is_err());
}

#[test]
fn refuses_destinations_that_would_damage_the_project() {
    let fixture = Fixture::new("refuse");
    let root = fixture.root();
    let settings = Fixture::settings();

    assert!(publish_project(&root, &settings, &root, false).is_err());
    assert!(publish_project(&root, &settings, &fixture.directory, false).is_err());
    assert!(publish_project(&root, &settings, &root.join("shipped"), false).is_err());
    assert!(!root.join("shipped").exists());
    assert!(publish_project(&root, &settings, &root.join(".publish"), false).is_ok());

    fixture.write("other/keep.txt", "keep");
    assert!(publish_project(&root, &settings, &fixture.path("other"), false).is_err());
    assert!(fixture.path("other/keep.txt").is_file());
}

#[test]
fn refuses_a_project_without_a_built_game() {
    let fixture = Fixture::new("unbuilt");
    let destination = fixture.path("out");
    let unnamed = ProjectSettings::default();
    assert!(publish_project(&fixture.root(), &unnamed, &destination, false).is_err());
    let missing = ProjectSettings {
        game_executable: "target/release/absent".to_owned(),
        ..Fixture::settings()
    };
    assert!(publish_project(&fixture.root(), &missing, &destination, false).is_err());
    assert!(!destination.exists());
}
