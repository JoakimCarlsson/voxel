//! Editor preferences: the flat `key = value` file format, per-user settings,
//! per-project editor state and the places they are stored.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use voxel_document::Guid;

pub use crate::subsystems::ui::guides::{GuideLine, decode_guide, encode_guide};

/// The separator between the pieces of a stored list.
const LIST_SEPARATOR: char = '|';
/// The name of the per-project editor state directory.
const PROJECT_STATE_DIRECTORY: &str = ".voxel-editor";
/// The directory used when the system has no per-user configuration directory.
const FALLBACK_DIRECTORY: &str = ".voxel-editor-user";

/// The accent colour of the editor theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccentColor {
    /// Warm amber.
    #[default]
    Amber,
    /// Cool blue.
    Blue,
}

/// A flat text file of `key = value` lines, kept sorted by key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyValueFile {
    /// The entries by key.
    values: BTreeMap<String, String>,
}

impl KeyValueFile {
    /// Stores a string value, replacing any existing one.
    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_owned(), value.to_owned());
    }

    /// Stores a floating-point value.
    pub fn set_float(&mut self, key: &str, value: f32) {
        self.set(key, &format!("{value:.6}"));
    }

    /// Stores an integer value.
    pub fn set_int(&mut self, key: &str, value: i32) {
        self.set(key, &value.to_string());
    }

    /// Stores a boolean as `true` or `false`.
    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, if value { "true" } else { "false" });
    }

    /// Stores a list of strings joined by `|`; the values must not contain `|`.
    pub fn set_list(&mut self, key: &str, values: &[String]) {
        self.set(key, &values.join(&LIST_SEPARATOR.to_string()));
    }

    /// Reads a string value, or the fallback when the key is absent.
    pub fn get(&self, key: &str, fallback: &str) -> String {
        self.values
            .get(key)
            .map_or_else(|| fallback.to_owned(), Clone::clone)
    }

    /// Reads a floating-point value, or the fallback when the key is absent or
    /// unparsable.
    pub fn get_float(&self, key: &str, fallback: f32) -> f32 {
        self.values
            .get(key)
            .and_then(|value| value.parse().ok())
            .unwrap_or(fallback)
    }

    /// Reads an integer value, or the fallback when the key is absent or
    /// unparsable.
    pub fn get_int(&self, key: &str, fallback: i32) -> i32 {
        self.values
            .get(key)
            .and_then(|value| value.parse().ok())
            .unwrap_or(fallback)
    }

    /// Reads a boolean, or the fallback unless the stored text is `true` or
    /// `false`.
    pub fn get_bool(&self, key: &str, fallback: bool) -> bool {
        match self.values.get(key).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => fallback,
        }
    }

    /// Reads a list of strings, skipping empty pieces.
    pub fn get_list(&self, key: &str) -> Vec<String> {
        self.values.get(key).map_or_else(Vec::new, |joined| {
            joined
                .split(LIST_SEPARATOR)
                .filter(|piece| !piece.is_empty())
                .map(str::to_owned)
                .collect()
        })
    }

    /// Serialises every entry as `key = value` lines.
    pub fn to_text(&self) -> String {
        self.values
            .iter()
            .map(|(key, value)| format!("{key} = {value}\n"))
            .collect()
    }

    /// Replaces the entries with those parsed from text; blank lines, `#` lines
    /// and lines without `=` are skipped.
    pub fn from_text(&mut self, text: &str) {
        self.values.clear();
        for raw in text.split('\n') {
            let line = trim_line(raw);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                self.set(trim_line(key), trim_line(value));
            }
        }
    }

    /// Writes the entries to a file, creating its directory; true when the file
    /// was written.
    pub fn save(&self, path: &Path) -> bool {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, self.to_text()).is_ok()
    }

    /// Replaces the entries with the contents of a file; false when the file
    /// could not be read.
    pub fn load(&mut self, path: &Path) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => {
                self.from_text(&String::from_utf8_lossy(&bytes));
                true
            }
            Err(_) => false,
        }
    }
}

/// Strips spaces, tabs and carriage returns from both ends.
fn trim_line(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\r'])
}

/// Per-user editor preferences, stored in the user configuration directory.
#[derive(Clone, Debug, PartialEq)]
pub struct UserSettings {
    /// The interface scale; 0 follows the display.
    pub display_scale: f32,
    /// The interface font size in points.
    pub font_size: f32,
    /// The theme accent.
    pub accent: AccentColor,
    /// Whether the Hierarchy panel shows.
    pub show_hierarchy: bool,
    /// Whether the Inspector panel shows.
    pub show_inspector: bool,
    /// Whether the Project panel shows.
    pub show_assets: bool,
    /// Whether the Console panel shows.
    pub show_console: bool,
    /// Whether the Profiler panel shows.
    pub show_profiler: bool,
    /// Whether a launched game writes a profile capture.
    pub profile_game: bool,
    /// Whether the viewport draws its grid.
    pub show_grid: bool,
    /// Whether the viewport draws gizmos.
    pub show_gizmos: bool,
    /// Whether the viewport previews the document's lighting.
    pub scene_lighting: bool,
    /// Whether attached command-line sessions are accepted.
    pub allow_attach: bool,
    /// Whether the interface canvas draws rulers.
    pub ui_rulers: bool,
    /// Whether the interface canvas draws a grid.
    pub ui_grid: bool,
    /// Whether interface edits snap to the grid.
    pub ui_snap: bool,
    /// The interface grid spacing.
    pub ui_grid_step: f32,
    /// The index of the Game panel's resolution preset.
    pub game_resolution: i32,
    /// The Game panel's zoom.
    pub game_zoom: f32,
    /// The project open when the editor last ran.
    pub last_project: PathBuf,
    /// The recently opened projects, newest first.
    pub recent_projects: Vec<String>,
}

impl Default for UserSettings {
    /// The settings of a first run.
    fn default() -> Self {
        Self {
            display_scale: 0.0,
            font_size: 15.0,
            accent: AccentColor::Amber,
            show_hierarchy: true,
            show_inspector: true,
            show_assets: true,
            show_console: true,
            show_profiler: true,
            profile_game: true,
            show_grid: true,
            show_gizmos: true,
            scene_lighting: true,
            allow_attach: true,
            ui_rulers: true,
            ui_grid: false,
            ui_snap: true,
            ui_grid_step: 8.0,
            game_resolution: 0,
            game_zoom: 1.0,
            last_project: PathBuf::new(),
            recent_projects: Vec::new(),
        }
    }
}

impl UserSettings {
    /// Loads the settings from a file, keeping current values for absent keys.
    pub fn read(&mut self, file: &KeyValueFile) {
        self.display_scale = file.get_float("display_scale", self.display_scale);
        self.font_size = file.get_float("font_size", self.font_size);
        self.accent = if file.get("accent", "amber") == "blue" {
            AccentColor::Blue
        } else {
            AccentColor::Amber
        };
        self.show_hierarchy = file.get_bool("show_hierarchy", self.show_hierarchy);
        self.show_inspector = file.get_bool("show_inspector", self.show_inspector);
        self.show_assets = file.get_bool("show_assets", self.show_assets);
        self.show_console = file.get_bool("show_console", self.show_console);
        self.show_profiler = file.get_bool("show_profiler", self.show_profiler);
        self.profile_game = file.get_bool("profile_game", self.profile_game);
        self.show_grid = file.get_bool("show_grid", self.show_grid);
        self.show_gizmos = file.get_bool("show_gizmos", self.show_gizmos);
        self.scene_lighting = file.get_bool("scene_lighting", self.scene_lighting);
        self.allow_attach = file.get_bool("allow_attach", self.allow_attach);
        self.ui_rulers = file.get_bool("ui_rulers", self.ui_rulers);
        self.ui_grid = file.get_bool("ui_grid", self.ui_grid);
        self.ui_snap = file.get_bool("ui_snap", self.ui_snap);
        self.ui_grid_step = file.get_float("ui_grid_step", self.ui_grid_step);
        self.game_resolution = file.get_int("game_resolution", self.game_resolution);
        self.game_zoom = file.get_float("game_zoom", self.game_zoom);
        self.last_project = PathBuf::from(file.get("last_project", ""));
        self.recent_projects = file.get_list("recent_projects");
    }

    /// Stores the settings into a file.
    pub fn write(&self, file: &mut KeyValueFile) {
        file.set_float("display_scale", self.display_scale);
        file.set_float("font_size", self.font_size);
        file.set(
            "accent",
            if self.accent == AccentColor::Blue {
                "blue"
            } else {
                "amber"
            },
        );
        file.set_bool("show_hierarchy", self.show_hierarchy);
        file.set_bool("show_inspector", self.show_inspector);
        file.set_bool("show_assets", self.show_assets);
        file.set_bool("show_console", self.show_console);
        file.set_bool("show_profiler", self.show_profiler);
        file.set_bool("profile_game", self.profile_game);
        file.set_bool("show_grid", self.show_grid);
        file.set_bool("show_gizmos", self.show_gizmos);
        file.set_bool("allow_attach", self.allow_attach);
        file.set_bool("ui_rulers", self.ui_rulers);
        file.set_bool("ui_grid", self.ui_grid);
        file.set_bool("ui_snap", self.ui_snap);
        file.set_float("ui_grid_step", self.ui_grid_step);
        file.set_bool("scene_lighting", self.scene_lighting);
        file.set_int("game_resolution", self.game_resolution);
        file.set_float("game_zoom", self.game_zoom);
        file.set("last_project", &generic_text(&self.last_project));
        file.set_list("recent_projects", &self.recent_projects);
    }
}

/// Per-project editor state: open documents, the current one, interface
/// guides and where the game was last published.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectState {
    /// The open documents relative to the asset root, in tab order.
    pub open_documents: Vec<String>,
    /// The current document relative to the asset root.
    pub current_document: String,
    /// The interface guides.
    pub guides: Vec<GuideLine>,
    /// Closed hierarchy nodes by document path relative to the asset root.
    pub hierarchy_closed: BTreeMap<String, Vec<Guid>>,
    /// Folders expanded in the Project panel.
    pub open_folders: Vec<String>,
    /// The folder shown in the Project panel.
    pub current_folder: String,
    /// The folder the game was last published into.
    pub publish_folder: String,
    /// Whether the last publish shipped the debug build.
    pub publish_debug: bool,
}

impl ProjectState {
    /// Loads the state from a file, dropping guides that fail to decode.
    pub fn read(&mut self, file: &KeyValueFile) {
        self.open_documents = file.get_list("open_documents");
        self.current_document = file.get("current_document", "");
        self.guides = file
            .get_list("ui_guides")
            .iter()
            .filter_map(|entry| decode_guide(entry))
            .collect();
        self.hierarchy_closed.clear();
        for entry in file.get_list("hierarchy_closed") {
            if let Some((path, id)) = entry.rsplit_once(';')
                && let Some(id) = Guid::from_text(id)
            {
                self.hierarchy_closed
                    .entry(path.to_owned())
                    .or_default()
                    .push(id);
            }
        }
        self.open_folders = file.get_list("open_folders");
        self.current_folder = file.get("current_folder", "");
        self.publish_folder = file.get("publish_folder", "");
        self.publish_debug = file.get_bool("publish_debug", false);
    }

    /// Stores the state into a file.
    pub fn write(&self, file: &mut KeyValueFile) {
        file.set_list("open_documents", &self.open_documents);
        file.set("current_document", &self.current_document);
        let encoded: Vec<String> = self.guides.iter().map(encode_guide).collect();
        file.set_list("ui_guides", &encoded);
        let closed: Vec<String> = self
            .hierarchy_closed
            .iter()
            .flat_map(|(path, ids)| ids.iter().map(move |id| format!("{path};{}", id.to_text())))
            .collect();
        file.set_list("hierarchy_closed", &closed);
        file.set_list("open_folders", &self.open_folders);
        file.set("current_folder", &self.current_folder);
        file.set("publish_folder", &self.publish_folder);
        file.set_bool("publish_debug", self.publish_debug);
    }
}

/// A path as text with forward slashes.
pub fn generic_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The per-user editor configuration directory, falling back to a folder in the
/// working directory.
pub fn user_settings_directory() -> PathBuf {
    voxel_window::preference_directory("voxel", "editor")
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_default()
                .join(FALLBACK_DIRECTORY)
        })
}

/// The path of the user settings file.
pub fn user_settings_path() -> PathBuf {
    user_settings_directory().join("editor.ini")
}

/// The path of the saved dock layout.
pub fn user_layout_path() -> PathBuf {
    user_settings_directory().join("layout.json")
}

/// The directory holding a project's per-project editor state.
pub fn project_state_directory(root: &Path) -> PathBuf {
    root.join(PROJECT_STATE_DIRECTORY)
}

/// The path of a project's editor state file.
pub fn project_state_path(root: &Path) -> PathBuf {
    project_state_directory(root).join("state.ini")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys round-trip through typed setters, getters and text.
    #[test]
    fn key_value_file_round_trips_typed_values() {
        let mut file = KeyValueFile::default();
        file.set("name", "demo");
        file.set_int("count", 7);
        file.set_bool("enabled", true);
        file.set_float("scale", 1.5);
        file.set_list("paths", &["a/b".to_owned(), "c/d".to_owned()]);

        assert_eq!(file.get("name", ""), "demo");
        assert_eq!(file.get("missing", "fallback"), "fallback");
        assert_eq!(file.get_int("count", 0), 7);
        assert_eq!(file.get_int("missing", 3), 3);
        assert!(file.get_bool("enabled", false));
        assert!(!file.get_bool("missing", false));
        assert!((file.get_float("scale", 0.0) - 1.5).abs() < 1e-6);
        assert_eq!(file.get_list("paths"), ["a/b", "c/d"]);
        assert!(file.get_list("missing").is_empty());

        let mut round_trip = KeyValueFile::default();
        round_trip.from_text(&file.to_text());
        assert_eq!(round_trip.get("name", ""), "demo");
        assert_eq!(round_trip.get_list("paths").len(), 2);
        assert!(round_trip.get_bool("enabled", false));
    }

    /// Comments, blank lines and lines without `=` are skipped.
    #[test]
    fn key_value_file_skips_comments_and_broken_lines() {
        let mut parsed = KeyValueFile::default();
        parsed.from_text("# a comment\n  spaced =  value  \nbroken\n\nx=1\n");
        assert_eq!(parsed.get("spaced", ""), "value");
        assert_eq!(parsed.get_int("x", 0), 1);
        assert!(parsed.get("broken", "").is_empty());
    }

    /// User settings keep their values through a file.
    #[test]
    fn user_settings_round_trip() {
        let settings = UserSettings {
            accent: AccentColor::Blue,
            show_console: false,
            font_size: 17.0,
            recent_projects: vec!["one".to_owned(), "two".to_owned()],
            ..UserSettings::default()
        };
        let mut written = KeyValueFile::default();
        settings.write(&mut written);

        let mut restored = UserSettings::default();
        restored.read(&written);
        assert_eq!(restored.accent, AccentColor::Blue);
        assert!(!restored.show_console);
        assert!((restored.font_size - 17.0).abs() < 1e-6);
        assert_eq!(restored.recent_projects.len(), 2);
        assert_eq!(restored, settings);
    }

    /// The settings and layout files have their fixed names.
    #[test]
    fn user_paths_have_fixed_names() {
        assert_eq!(
            user_settings_path().file_name().and_then(|n| n.to_str()),
            Some("editor.ini")
        );
        assert_eq!(
            user_layout_path().file_name().and_then(|n| n.to_str()),
            Some("layout.json")
        );
    }

    /// Project state keeps documents and guides, and drops undecodable guides.
    #[test]
    fn project_state_round_trip_drops_bad_guides() {
        let state = ProjectState {
            open_documents: vec!["scenes/a.scene".to_owned()],
            current_document: "scenes/a.scene".to_owned(),
            guides: vec![
                GuideLine {
                    document: "ui/menu.ui".to_owned(),
                    vertical: true,
                    position: 12.5,
                },
                GuideLine {
                    document: "ui/menu.ui".to_owned(),
                    vertical: false,
                    position: -4.0,
                },
            ],
            ..ProjectState::default()
        };
        let mut file = KeyValueFile::default();
        state.write(&mut file);
        file.set_list(
            "ui_guides",
            &[encode_guide(&state.guides[0]), "garbage".to_owned()],
        );

        let mut restored = ProjectState::default();
        restored.read(&file);
        assert_eq!(restored.open_documents, state.open_documents);
        assert_eq!(restored.current_document, "scenes/a.scene");
        assert_eq!(restored.guides, vec![state.guides[0].clone()]);
    }

    /// Guides decode only from the `document;axis;position` shape.
    #[test]
    fn guides_decode_strictly() {
        let guide = GuideLine {
            document: "a;b.ui".to_owned(),
            vertical: false,
            position: 3.25,
        };
        assert_eq!(decode_guide(&encode_guide(&guide)), Some(guide));
        assert_eq!(decode_guide(""), None);
        assert_eq!(decode_guide(";v;1"), None);
        assert_eq!(decode_guide("doc;vv;1"), None);
        assert_eq!(decode_guide("doc;v;abc"), None);
    }

    /// A file written and loaded again holds the same entries.
    #[test]
    fn key_value_file_saves_and_loads() {
        let directory = crate::testing::ScratchDirectory::new("settings");
        let path = directory.path().join("nested").join("editor.ini");
        let mut file = KeyValueFile::default();
        file.set("key", "value");
        assert!(file.save(&path));

        let mut loaded = KeyValueFile::default();
        assert!(loaded.load(&path));
        assert_eq!(loaded, file);
        assert!(!loaded.load(&directory.path().join("absent.ini")));
    }
}
