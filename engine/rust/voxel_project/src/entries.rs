//! Creating and deleting the files and folders of a project.

use std::fs;
use std::path::Path;

use voxel_document::{
    AudioResource, ClipAsset, EntityAsset, FormatKind, ParticleEffect, SceneAsset,
    describe_io_error, ensure_asset_meta, meta_path, replace_file, write_audio_text,
    write_clip_text, write_entity_text, write_particle_text, write_scene_text,
};

/// Success flag with a message that is a result or an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the operation succeeded.
    pub ok: bool,
    /// The name of what was made on success, the reason on failure.
    pub message: String,
}

impl Outcome {
    /// A success carrying a message.
    pub fn success(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
        }
    }

    /// A failure carrying its reason.
    pub fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
        }
    }
}

/// A kind of authored document that can be created empty, numbered as the C++
/// `DocumentAssetKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DocumentKind {
    /// A `.scene` file.
    Scene = 0,
    /// A `.prefab` file.
    Prefab = 1,
    /// A `.ui` file.
    Ui = 2,
    /// An audio resource file.
    AudioResource = 3,
    /// An animation clip file.
    Animation = 4,
    /// A particle effect file.
    Particles = 5,
}

impl DocumentKind {
    /// The kind a wire code names.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Scene),
            1 => Some(Self::Prefab),
            2 => Some(Self::Ui),
            3 => Some(Self::AudioResource),
            4 => Some(Self::Animation),
            5 => Some(Self::Particles),
            _ => None,
        }
    }

    /// The text of an empty document of the kind that lives at `path`.
    fn empty_text(self, path: &Path) -> String {
        match self {
            Self::Scene => write_scene_text(&SceneAsset::default()),
            Self::Prefab => write_entity_text(FormatKind::Prefab, &EntityAsset::default()),
            Self::Ui => write_entity_text(FormatKind::Ui, &EntityAsset::default()),
            Self::AudioResource => write_audio_text(&AudioResource::default()),
            Self::Animation => write_clip_text(&ClipAsset {
                name: path
                    .file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
                ..ClipAsset::default()
            }),
            Self::Particles => write_particle_text(&ParticleEffect::default()),
        }
    }
}

/// The file name of a path as text.
fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Creates a folder, failing when the path already exists.
pub fn create_folder(folder: &Path) -> Outcome {
    if folder.exists() {
        return Outcome::failure(format!("{} already exists", name_of(folder)));
    }
    match fs::create_dir_all(folder) {
        Ok(()) => Outcome::success(name_of(folder)),
        Err(problem) => Outcome::failure(format!(
            "Could not create {}: {}",
            folder.display(),
            describe_io_error(&problem)
        )),
    }
}

/// Writes an empty document of a kind with a new sidecar, failing when the path
/// exists.
pub fn create_document(path: &Path, kind: DocumentKind) -> Outcome {
    if path.exists() {
        return Outcome::failure(format!("{} already exists", name_of(path)));
    }
    let written = replace_file(path, kind.empty_text(path).as_bytes(), None)
        .and_then(|()| ensure_asset_meta(path, false).map(|_| ()));
    match written {
        Ok(()) => Outcome::success(name_of(path)),
        Err(problem) => Outcome::failure(problem),
    }
}

/// Deletes a file with its sidecar, or a folder recursively.
pub fn remove_entry(path: &Path) -> Outcome {
    if !path.exists() {
        return Outcome::failure(format!("no such entry {}", path.display()));
    }
    let removed = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(problem) = removed {
        return Outcome::failure(format!(
            "Could not delete {}: {}",
            path.display(),
            describe_io_error(&problem)
        ));
    }
    let _ = fs::remove_file(meta_path(path));
    Outcome::success(name_of(path))
}
