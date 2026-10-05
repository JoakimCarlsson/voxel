//! Shared fixtures: throwaway directories and projects, the sample scene, value
//! accessors and file helpers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use voxel_authoring::document::{make_component, make_entity};
use voxel_authoring::registry::Registry;
use voxel_cli::command::{Execution, execute};
use voxel_cli::output::Value;
use voxel_document::{
    EntityAsset, FormatKind, Guid, ProjectSettings, SceneAsset, ensure_asset_meta,
    read_entity_text, read_scene_text, read_text_file, replace_file, write_scene_text,
};
use voxel_project::{ensure_state_directory, save_project};

/// Distinguishes the directories of tests that run at the same time.
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// Unwraps an option, failing the test with the description when it is empty.
pub fn some<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(inner) => inner,
        None => panic!("expected {what}"),
    }
}

/// Unwraps a result, failing the test with the description and the error.
pub fn good<T, E: std::fmt::Display>(value: Result<T, E>, what: &str) -> T {
    match value {
        Ok(inner) => inner,
        Err(problem) => panic!("{what}: {problem}"),
    }
}

/// A directory under the cargo target directory that is removed when dropped.
pub struct TempDirectory {
    /// The directory.
    path: PathBuf,
}

impl TempDirectory {
    /// Creates an empty directory whose name carries the label.
    pub fn new(label: &str) -> Self {
        let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::SeqCst);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("voxel-cli-{label}-{}-{serial}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        let _ = fs::create_dir_all(&path);
        Self { path }
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirectory {
    /// Removes the directory and everything in it.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The entities of the sample scene.
#[derive(Clone, Copy, Debug, Default)]
pub struct SampleScene {
    /// The root entity.
    pub parent: Guid,
    /// The plain child of the root.
    pub child: Guid,
    /// The child of the root that carries a point light.
    pub light: Guid,
    /// The point light component.
    pub light_component: Guid,
}

/// A project directory holding a sample scene.
pub struct TempProject {
    /// The directory the project lives in.
    directory: TempDirectory,
    /// The entities of the scene.
    sample: SampleScene,
}

impl TempProject {
    /// Creates a project named Sample with `scenes/main.scene` as its startup
    /// scene.
    pub fn new(label: &str) -> Self {
        let directory = TempDirectory::new(label);
        let settings = ProjectSettings {
            name: "Sample".to_owned(),
            asset_root: ".".to_owned(),
            startup_scene: "scenes/main.scene".to_owned(),
            ..ProjectSettings::default()
        };
        let _ = save_project(directory.path(), &settings);
        ensure_state_directory(directory.path());
        let _ = fs::create_dir_all(directory.path().join("scenes"));
        let _ = fs::create_dir_all(directory.path().join("vox"));
        let mut project = Self {
            directory,
            sample: SampleScene::default(),
        };
        project.write_scene();
        project
    }

    /// Creates a project with the default label.
    pub fn standard() -> Self {
        Self::new("project")
    }

    /// The project root.
    pub fn root(&self) -> &Path {
        self.directory.path()
    }

    /// The entities of the sample scene.
    pub const fn sample(&self) -> &SampleScene {
        &self.sample
    }

    /// The path of the sample scene.
    pub fn scene_path(&self) -> PathBuf {
        self.root().join("scenes").join("main.scene")
    }

    /// Runs a command line in the project as if its output were piped.
    pub fn run(&self, arguments: &[&str]) -> Execution {
        run_in(arguments, self.root(), false)
    }

    /// Runs a command line in the project as if its output were a terminal.
    pub fn run_human(&self, arguments: &[&str]) -> Execution {
        run_in(arguments, self.root(), true)
    }

    /// Writes the sample scene: a root with a plain child and a point light.
    fn write_scene(&mut self) {
        let parent = make_entity("Root");
        let mut child = make_entity("Child");
        child.parent = parent.id;
        child.order = 1;
        let mut light = make_entity("Key light");
        light.parent = parent.id;
        light.order = 2;

        let registry = Registry::builtin();
        if let Some(schema) = registry.find("voxel.point_light") {
            let record = make_component(schema);
            self.sample.light_component = record.id;
            light.components.push(record);
        }

        self.sample.parent = parent.id;
        self.sample.child = child.id;
        self.sample.light = light.id;
        let mut asset = SceneAsset::default();
        asset.content.entities.push(parent);
        asset.content.entities.push(child);
        asset.content.entities.push(light);
        save_scene(&asset, &self.scene_path());
    }
}

/// Runs a command line in a directory.
pub fn run_in(arguments: &[&str], directory: &Path, interactive: bool) -> Execution {
    let owned: Vec<String> = arguments.iter().map(|text| (*text).to_owned()).collect();
    execute(&owned, directory, interactive, None)
}

/// Writes text to a file through a temporary and creates its sidecar.
pub fn save_text(path: &Path, text: &str, is_audio: bool) {
    good(
        replace_file(path, text.as_bytes(), None),
        "writing a document",
    );
    good(ensure_asset_meta(path, is_audio), "writing a sidecar");
}

/// Writes a scene file with its sidecar.
pub fn save_scene(asset: &SceneAsset, path: &Path) {
    save_text(path, &write_scene_text(asset), false);
}

/// Reads a scene file.
pub fn load_scene(path: &Path) -> SceneAsset {
    let text = good(read_text_file(path), "reading a scene");
    good(read_scene_text(&text), "parsing a scene")
}

/// Reads a prefab file.
pub fn load_prefab(path: &Path) -> EntityAsset {
    let text = good(read_text_file(path), "reading a prefab");
    good(
        read_entity_text(FormatKind::Prefab, &text),
        "parsing a prefab",
    )
}

/// Writes bytes to a file, creating its directory.
pub fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    good(fs::write(path, bytes), "writing a file");
}

/// Reads a file as text; empty when it cannot be read.
pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// The address of an entity of the sample scene.
pub fn address_of(node: Guid) -> String {
    format!("scenes/main.scene#{}", node.to_text())
}

/// Whether the text contains the needle.
pub fn contains(text: &str, needle: &str) -> bool {
    text.contains(needle)
}

/// The member as text; empty when it is missing.
pub fn text_at(value: &Value, key: &str) -> String {
    value.find(key).map(Value::scalar_text).unwrap_or_default()
}

/// The member as an integer; zero when it is missing.
pub fn number_at(value: &Value, key: &str) -> i64 {
    value.find(key).map_or(0, Value::as_int)
}

/// The member as a boolean; false when it is missing.
pub fn flag_at(value: &Value, key: &str) -> bool {
    value.find(key).is_some_and(Value::as_bool)
}

/// The size of a member; zero when it is missing.
pub fn count_at(value: &Value, key: &str) -> usize {
    value.find(key).map_or(0, Value::len)
}

/// The member, or null when it is missing.
pub fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    static EMPTY: Value = Value::Null;
    value.find(key).unwrap_or(&EMPTY)
}

/// The first row whose member equals the wanted text.
pub fn find_row<'a>(table: &'a Value, key: &str, wanted: &str) -> Option<&'a Value> {
    table
        .items()
        .iter()
        .find(|row| row.find(key).is_some_and(|found| found.as_text() == wanted))
}

/// The value of a float property of a component; zero when it is missing.
pub fn property_float(component: &voxel_document::ComponentRecord, key: &str) -> f32 {
    component
        .properties
        .iter()
        .find(|entry| entry.key == key)
        .map_or(0.0, |entry| entry.value.number)
}
