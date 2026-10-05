//! The classification of project files by extension and the directories a
//! project never lists.

use std::path::Path;

/// Directory names the project tree never lists or watches.
const IGNORED_NAMES: [&str; 7] = [
    "build",
    ".git",
    ".voxel-editor",
    ".vs",
    ".idea",
    "out",
    ".cache",
];

/// The extensions of audio files.
pub const AUDIO_EXTENSIONS: [&str; 3] = [".wav", ".flac", ".mp3"];
/// The extension of audio resource documents.
pub const AUDIO_RESOURCE_EXTENSION: &str = ".audio";
/// The extension of animation clip documents.
pub const ANIMATION_EXTENSION: &str = ".anim";
/// The extension of particle effect documents.
pub const PARTICLES_EXTENSION: &str = ".particles";

/// The classification of a project file or folder, numbered as the C++
/// `EntryKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EntryKind {
    /// A directory.
    Folder = 0,
    /// A `.vox` model.
    Vox = 1,
    /// A `.scene` document.
    Scene = 2,
    /// A `.prefab` document.
    Prefab = 3,
    /// A `.ui` document.
    Ui = 4,
    /// An audio file.
    Audio = 5,
    /// An audio resource document.
    AudioResource = 6,
    /// An animation clip document.
    Animation = 7,
    /// A particle effect document.
    Particles = 8,
    /// A C++ source or header.
    Source = 9,
    /// A plain text file.
    Text = 10,
    /// Anything else.
    Other = 11,
}

/// The extension of a path with its dot, in lower case; empty without one.
pub fn lowered_extension(path: &Path) -> String {
    path.extension().map_or_else(String::new, |extension| {
        format!(".{}", extension.to_string_lossy().to_ascii_lowercase())
    })
}

/// Tells whether a path has an audio file extension.
pub fn is_audio_path(path: &Path) -> bool {
    AUDIO_EXTENSIONS.contains(&lowered_extension(path).as_str())
}

/// Tells whether a path is a metadata sidecar.
pub fn is_meta_path(path: &Path) -> bool {
    lowered_extension(path) == ".meta"
}

/// Tells whether a path has an asset extension.
pub fn is_asset_path(path: &Path) -> bool {
    let extension = lowered_extension(path);
    matches!(extension.as_str(), ".vox" | ".scene" | ".prefab" | ".ui")
        || extension == AUDIO_RESOURCE_EXTENSION
        || extension == ANIMATION_EXTENSION
        || extension == PARTICLES_EXTENSION
        || is_audio_path(path)
}

/// The extensions an asset scan looks for.
pub fn asset_extensions() -> Vec<String> {
    let mut extensions: Vec<String> = [
        ".vox",
        ".scene",
        ".prefab",
        ".ui",
        AUDIO_RESOURCE_EXTENSION,
        ANIMATION_EXTENSION,
        PARTICLES_EXTENSION,
    ]
    .iter()
    .map(|extension| (*extension).to_owned())
    .collect();
    extensions.extend(
        AUDIO_EXTENSIONS
            .iter()
            .map(|extension| (*extension).to_owned()),
    );
    extensions
}

/// The kind a path's extension implies, case-insensitive.
pub fn entry_kind_of(path: &Path) -> EntryKind {
    let extension = lowered_extension(path);
    match extension.as_str() {
        ".vox" => EntryKind::Vox,
        ".scene" => EntryKind::Scene,
        ".prefab" => EntryKind::Prefab,
        ".ui" => EntryKind::Ui,
        ANIMATION_EXTENSION => EntryKind::Animation,
        AUDIO_RESOURCE_EXTENSION => EntryKind::AudioResource,
        PARTICLES_EXTENSION => EntryKind::Particles,
        _ if is_audio_path(path) => EntryKind::Audio,
        ".cpp" | ".hpp" | ".h" | ".cc" | ".cxx" | ".ixx" => EntryKind::Source,
        ".txt" | ".md" | ".json" | ".ini" | ".voxel" | ".cmake" | ".toml" | ".yaml" | ".yml" => {
            EntryKind::Text
        }
        _ => EntryKind::Other,
    }
}

/// Tells whether a directory name is hidden or one the project tree skips.
pub fn is_ignored_directory(name: &str) -> bool {
    name.starts_with('.') || IGNORED_NAMES.contains(&name)
}

/// Tells whether any component of a relative path is an ignored directory.
pub fn is_ignored_relative(relative: &str) -> bool {
    relative.split('/').any(is_ignored_directory)
}
