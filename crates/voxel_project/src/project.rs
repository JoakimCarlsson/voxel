//! A project directory: its settings file, editor state directory, game
//! executable, new-project scaffolding and build steps.

use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::{ProjectSettings, read_project_text, write_file, write_project_text};

use crate::behavior::module_source;
use crate::entries::{DocumentKind, Outcome, create_document};

/// The name of the settings file at a project's root.
pub(crate) const SETTINGS_NAME: &str = "project.voxel";
/// The name of the per-project editor state directory.
const STATE_DIRECTORY_NAME: &str = ".voxel-editor";
/// The name of the exported schema beside the game executable.
const SCHEMA_NAME: &str = "voxel_schema.json";

/// The manifest of a new project.
const MANIFEST_TEMPLATE: &str = include_str!("../templates/Cargo.toml.in");

/// The entry point of a new game.
const MAIN_TEMPLATE: &str = include_str!("../templates/main.rs.in");

/// The ignore file of a new project.
const IGNORE_TEMPLATE: &str = include_str!("../templates/gitignore.in");

/// One process of a project build with its progress and failure messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildStep {
    /// The program to run.
    pub executable: String,
    /// The arguments it is given.
    pub arguments: Vec<String>,
    /// The directory it runs in.
    pub working_directory: PathBuf,
    /// What the step is doing, in the present participle.
    pub description: String,
    /// The message reported when the step fails.
    pub failure_message: String,
}

/// A path as text with forward slashes, as a manifest takes it.
fn generic(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// The path of a project's settings file.
pub(crate) fn settings_path(root: &Path) -> PathBuf {
    root.join(SETTINGS_NAME)
}

/// The directory holding per-project editor state.
fn state_directory(root: &Path) -> PathBuf {
    root.join(STATE_DIRECTORY_NAME)
}

/// Creates the state directory with a `.gitignore` that ignores its contents.
pub fn ensure_state_directory(root: &Path) {
    let directory = state_directory(root);
    let _ = fs::create_dir_all(&directory);
    let ignore = directory.join(".gitignore");
    if !ignore.exists() {
        let _ = write_file(&ignore, b"*\n");
    }
}

/// Reads the settings file, using defaults for missing or invalid keys and the
/// directory's name for a missing project name.
pub fn load_project(root: &Path) -> ProjectSettings {
    let source = fs::read(settings_path(root)).unwrap_or_default();
    let name = root
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    read_project_text(&source, &name)
}

/// Writes the settings file; true when it was written.
pub fn save_project(root: &Path, settings: &ProjectSettings) -> bool {
    write_file(
        &settings_path(root),
        write_project_text(settings).as_bytes(),
    )
    .is_ok()
}

/// The absolute game executable path; empty when none is configured.
pub fn project_binary(root: &Path, settings: &ProjectSettings) -> PathBuf {
    if root.as_os_str().is_empty() || settings.game_executable.is_empty() {
        return PathBuf::new();
    }
    let joined = root.join(&settings.game_executable);
    std::path::absolute(&joined).unwrap_or(joined)
}

/// The exported schema path beside the game executable; empty when none is
/// configured.
pub fn project_schema_path(root: &Path, settings: &ProjectSettings) -> PathBuf {
    let binary = project_binary(root, settings);
    binary
        .parent()
        .map_or_else(PathBuf::new, |parent| parent.join(SCHEMA_NAME))
}

/// A name as a valid Cargo package name: lower case letters, digits and
/// underscores, with a `p` prefix when it is empty or starts with a digit.
fn sanitized(name: &str) -> String {
    let mut value: String = name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte.to_ascii_lowercase())
            } else {
                '_'
            }
        })
        .collect();
    if value
        .chars()
        .next()
        .is_none_or(|first| first.is_ascii_digit())
    {
        value.insert(0, 'p');
    }
    value
}

/// A text as the contents of a TOML basic string.
fn toml_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The path of a built game relative to its project: the release build Cargo
/// writes for a package.
fn built_executable(package: &str) -> String {
    format!("target/release/{package}{}", std::env::consts::EXE_SUFFIX)
}

/// The `Cargo.toml` of a new project.
fn project_manifest(package: &str, engine_dir: &str) -> String {
    MANIFEST_TEMPLATE
        .replace("@NAME@", package)
        .replace("@ENGINE@", &toml_string(engine_dir))
}

/// Creates a new project in a directory from the project templates: a
/// `Cargo.toml`, a game entry point and behaviour module, a settings file, a
/// first scene, an ignore file and the editor state directory. The game depends
/// on the `voxel_engine` crate at `engine_dir`.
pub fn create_project(root: &Path, engine_dir: &Path) -> Outcome {
    if fs::create_dir_all(root).is_err() {
        return Outcome::failure(format!("Could not create {}", root.display()));
    }
    let _ = fs::create_dir_all(root.join("vox"));
    let _ = fs::create_dir_all(root.join("scenes"));
    if engine_dir.as_os_str().is_empty() {
        return Outcome::failure("This build has no engine source path compiled in");
    }
    let name = root
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let package = sanitized(&name);
    let manifest = project_manifest(&package, &generic(engine_dir));
    let files = [
        ("Cargo.toml", manifest.as_str()),
        ("src/main.rs", MAIN_TEMPLATE),
        ("src/behaviors/mod.rs", &module_source(&[])),
        (".gitignore", IGNORE_TEMPLATE),
    ];
    for (relative, text) in files {
        if write_file(&root.join(relative), text.as_bytes()).is_err() {
            return Outcome::failure(format!("Could not write {relative}"));
        }
    }
    let settings = ProjectSettings {
        name: name.clone(),
        asset_root: ".".to_owned(),
        game_executable: built_executable(&package),
        startup_scene: "scenes/main.scene".to_owned(),
        ..ProjectSettings::default()
    };
    if !save_project(root, &settings) {
        return Outcome::failure("Could not write project.voxel");
    }
    let scene = root.join("scenes").join("main.scene");
    if !scene.exists() {
        let made = create_document(&scene, DocumentKind::Scene);
        if !made.ok {
            return made;
        }
    }
    ensure_state_directory(root);
    Outcome::success(name)
}

/// The step that compiles a project with Cargo, optimized or not.
pub(crate) fn compile_step(root: &Path, release: bool) -> BuildStep {
    let mut arguments = vec!["build".to_owned()];
    if release {
        arguments.push("--release".to_owned());
    }
    arguments.extend([
        "--config".to_owned(),
        "term.progress.when='always'".to_owned(),
        "--config".to_owned(),
        "term.progress.width=80".to_owned(),
    ]);
    BuildStep {
        executable: "cargo".to_owned(),
        arguments,
        working_directory: root.to_path_buf(),
        description: "Compiling".to_owned(),
        failure_message: "Building the project failed".to_owned(),
    }
}

/// The compile and schema export steps that build a project.
pub fn build_steps(root: &Path, settings: &ProjectSettings) -> Vec<BuildStep> {
    let mut steps = vec![compile_step(root, true)];
    let binary = project_binary(root, settings);
    let schema = project_schema_path(root, settings);
    if binary.as_os_str().is_empty() || schema.as_os_str().is_empty() {
        return steps;
    }
    steps.push(BuildStep {
        executable: generic(&binary),
        arguments: vec!["--voxel-export-schema".to_owned(), generic(&schema)],
        working_directory: root.to_path_buf(),
        description: "Exporting schema".to_owned(),
        failure_message: "Exporting the game schema failed".to_owned(),
    });
    steps
}
