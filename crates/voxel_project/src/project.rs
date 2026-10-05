//! A project directory: its settings file, editor state directory, game
//! executable, new-project scaffolding and build steps.

use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::{ProjectSettings, read_project_text, write_file, write_project_text};

use crate::entries::{DocumentKind, Outcome, create_document};

/// The name of the settings file at a project's root.
const SETTINGS_NAME: &str = "project.voxel";
/// The name of the per-project editor state directory.
const STATE_DIRECTORY_NAME: &str = ".voxel-editor";
/// The name of the exported schema beside the game executable.
const SCHEMA_NAME: &str = "voxel_schema.json";

/// The source of the game a new project starts from.
const PLAYER_SOURCE: &str = include_str!("../../../cpp/engine/templates/player.cpp.in");

/// The CMake glob that gathers a game's sources.
const SOURCE_GLOB: &str = "file(GLOB VOXEL_GAME_SOURCES CONFIGURE_DEPENDS\n     \"${CMAKE_CURRENT_SOURCE_DIR}/src/*.cpp\")\n";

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

/// A path as text with forward slashes, as CMake takes it.
fn generic(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// The path of a project's settings file.
fn settings_path(root: &Path) -> PathBuf {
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

/// A name as a valid CMake target: non-alphanumeric bytes become underscores
/// and an empty name or one starting with a digit gets a `p` prefix.
fn sanitized(name: &str) -> String {
    let mut value: String = name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte)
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

/// The `CMakeLists.txt` of a new project.
fn project_lists(target: &str, engine_dir: &str) -> String {
    let mut lists = String::new();
    lists.push_str("cmake_minimum_required(VERSION 3.25)\n\n");
    lists.push_str(&format!("project({target} LANGUAGES C CXX)\n\n"));
    lists.push_str(&format!(
        "set(VOXEL_ENGINE_DIR \"{engine_dir}\"\n    CACHE PATH \"Voxel engine source directory\")\n\n"
    ));
    lists.push_str("add_subdirectory(\"${VOXEL_ENGINE_DIR}\"\n");
    lists.push_str("                 \"${CMAKE_BINARY_DIR}/voxel-engine\")\n\n");
    lists.push_str(SOURCE_GLOB);
    lists.push('\n');
    lists.push_str(&format!(
        "add_executable({target} ${{VOXEL_GAME_SOURCES}})\n"
    ));
    lists.push_str(&format!(
        "target_link_libraries({target} PRIVATE voxel::engine)\n"
    ));
    lists.push_str(&format!(
        "target_compile_features({target} PRIVATE cxx_std_23)\n"
    ));
    lists.push_str(&format!(
        "set_target_properties({target} PROPERTIES CXX_EXTENSIONS OFF)\n"
    ));
    lists
}

/// Creates a new project in a directory from the project template: a
/// `CMakeLists.txt`, a game source, a settings file, a first scene and the
/// editor state directory.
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
    let target = sanitized(&name);
    let lists = project_lists(&target, &generic(engine_dir));
    if write_file(&root.join("CMakeLists.txt"), lists.as_bytes()).is_err() {
        return Outcome::failure("Could not write CMakeLists.txt");
    }
    if write_file(&root.join("src").join("main.cpp"), PLAYER_SOURCE.as_bytes()).is_err() {
        return Outcome::failure("Could not write src/main.cpp");
    }
    let settings = ProjectSettings {
        name: name.clone(),
        asset_root: ".".to_owned(),
        game_executable: format!("build/{target}.exe"),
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

/// The configure, compile and schema export steps that build a project.
pub fn build_steps(root: &Path, settings: &ProjectSettings) -> Vec<BuildStep> {
    let build = root.join("build");
    let mut steps = vec![
        BuildStep {
            executable: "cmake".to_owned(),
            arguments: vec![
                "-S".to_owned(),
                generic(root),
                "-B".to_owned(),
                generic(&build),
                "-G".to_owned(),
                "Ninja".to_owned(),
                "-DCMAKE_BUILD_TYPE=Release".to_owned(),
            ],
            working_directory: root.to_path_buf(),
            description: "Configuring".to_owned(),
            failure_message: "Configuring the project failed".to_owned(),
        },
        BuildStep {
            executable: "cmake".to_owned(),
            arguments: vec!["--build".to_owned(), generic(&build)],
            working_directory: root.to_path_buf(),
            description: "Compiling".to_owned(),
            failure_message: "Building the project failed".to_owned(),
        },
    ];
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
