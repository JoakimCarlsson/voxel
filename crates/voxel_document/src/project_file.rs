//! The `project.voxel` file: one `key = value` setting per line.

/// The settings a project file holds; paths are text, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSettings {
    /// The project name.
    pub name: String,
    /// The game executable relative to the project root.
    pub game_executable: String,
    /// The arguments the game is started with.
    pub game_arguments: String,
    /// The directory assets live in, relative to the project root.
    pub asset_root: String,
    /// The scene the game starts in.
    pub startup_scene: String,
    /// The viewport width in pixels.
    pub viewport_width: i32,
    /// The viewport height in pixels.
    pub viewport_height: i32,
}

impl Default for ProjectSettings {
    /// An untitled project with the default viewport.
    fn default() -> Self {
        Self {
            name: "Untitled Project".to_owned(),
            game_executable: String::new(),
            game_arguments: String::new(),
            asset_root: ".".to_owned(),
            startup_scene: String::new(),
            viewport_width: 1280,
            viewport_height: 720,
        }
    }
}

/// Strips spaces, tabs and carriage returns from both ends.
fn trim(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\r'])
}

/// Parses a positive pixel extent the way `std::from_chars` reads an integer:
/// an optional minus sign and the leading digits, trailing text ignored.
fn to_extent(value: &str, fallback: i32) -> i32 {
    let digits = value.strip_prefix('-').unwrap_or(value);
    let count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if count == 0 {
        return fallback;
    }
    let end = value.len() - digits.len() + count;
    match value.get(..end).map(str::parse::<i32>) {
        Some(Ok(parsed)) if parsed > 0 => parsed,
        _ => fallback,
    }
}

/// Parses a project file; the name defaults to the name of the project directory.
pub fn read_project_text(source: &[u8], directory_name: &str) -> ProjectSettings {
    let text = String::from_utf8_lossy(source);
    let mut settings = ProjectSettings {
        name: directory_name.to_owned(),
        ..ProjectSettings::default()
    };
    for line in text.split('\n') {
        let line = trim(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (trim(key), trim(value));
        match key {
            "name" => settings.name = value.to_owned(),
            "game_executable" => settings.game_executable = value.to_owned(),
            "game_arguments" => settings.game_arguments = value.to_owned(),
            "asset_root" => {
                settings.asset_root = if value.is_empty() { "." } else { value }.to_owned();
            }
            "startup_scene" => settings.startup_scene = value.to_owned(),
            "viewport_width" => settings.viewport_width = to_extent(value, 1280),
            "viewport_height" => settings.viewport_height = to_extent(value, 720),
            _ => {}
        }
    }
    if settings.name.is_empty() {
        directory_name.clone_into(&mut settings.name);
    }
    settings
}

/// Serialises a project file with its keys in alphabetical order.
pub fn write_project_text(settings: &ProjectSettings) -> String {
    format!(
        "asset_root = {}\ngame_arguments = {}\ngame_executable = {}\nname = {}\nstartup_scene = {}\nviewport_height = {}\nviewport_width = {}\n",
        settings.asset_root,
        settings.game_arguments,
        settings.game_executable,
        settings.name,
        settings.startup_scene,
        settings.viewport_height,
        settings.viewport_width,
    )
}
