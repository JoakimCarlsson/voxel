//! The seams between the audio subsystem and the rest of the editor.

use std::path::{Path, PathBuf};

use voxel_audio::Clip;
use voxel_document::{AssetReference, Guid};

use voxel_document::AudioResource;

/// Where the audio subsystem reports to the user.
pub trait Console {
    /// Logs an error.
    fn error(&mut self, message: &str);
    /// Logs a warning.
    fn warning(&mut self, message: &str);
    /// Logs a success.
    fn success(&mut self, message: &str);
}

/// An audio clip as the preview loads it.
#[derive(Clone, Debug)]
pub enum PreviewClip {
    /// A clip decoded up front.
    Decoded(Clip),
    /// A clip decoded from this file while it plays.
    Streamed(PathBuf),
}

/// The project and its assets, as the audio subsystem needs them.
pub trait AudioAssets {
    /// Returns the asset root every project-relative path is under.
    fn root(&self) -> &Path;
    /// Returns the directory previous file contents are kept in on a save, if
    /// the project keeps any.
    fn backup_directory(&self) -> Option<PathBuf>;
    /// Returns the identity of the asset at a project-relative path, or `None`
    /// when it has no sidecar.
    fn asset_id(&self, relative: &str) -> Option<Guid>;
    /// Returns the project-relative path of an asset identity, or `None` when
    /// the project does not hold it.
    fn asset_path(&self, asset: Guid) -> Option<String>;
    /// Returns the project-relative path a reference currently names.
    fn resolve(&self, reference: &AssetReference) -> String;
    /// Loads the `.audio` resource at a project-relative path.
    ///
    /// # Errors
    ///
    /// Returns the reason the resource could not be loaded.
    fn audio_resource(&mut self, relative: &str) -> Result<AudioResource, String>;
    /// Loads the clip at a project-relative path, streamed or decoded as its
    /// sidecar policy asks.
    ///
    /// # Errors
    ///
    /// Returns the reason the clip could not be loaded.
    fn audio_clip(&mut self, relative: &str) -> Result<PreviewClip, String>;
    /// Called after a resource was saved, so the library forgets the file and
    /// the asset index and project tree rescan.
    fn saved(&mut self, relative: &str);
}
