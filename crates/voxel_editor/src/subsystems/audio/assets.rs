//! The audio subsystem's view of the editor: the project's assets and the
//! console behind the traits the headless logic is written against.

use std::path::{Path, PathBuf};

use voxel_audio::{StreamPolicy, resolved_stream_policy};
use voxel_document::{AssetReference, AudioPolicy, AudioResource, Guid, load_asset_meta};

use super::host::{AudioAssets, Console, PreviewClip};
use crate::app::console_log::{ConsoleLog, LogLevel};
use crate::app::context::EditorContext;
use crate::app::settings::project_state_directory;

/// The editor's project as [`AudioAssets`].
pub struct ProjectAudioAssets<'a> {
    /// The editor state holding the asset library and the project.
    context: &'a mut EditorContext,
}

impl<'a> ProjectAudioAssets<'a> {
    /// The assets of the open project.
    pub fn new(context: &'a mut EditorContext) -> Self {
        Self { context }
    }
}

/// The stream policy a sidecar asks for.
fn requested_policy(path: &Path) -> StreamPolicy {
    match load_asset_meta(path) {
        Ok(Some(meta)) => match meta.audio_policy {
            AudioPolicy::Automatic => StreamPolicy::Automatic,
            AudioPolicy::Decompressed => StreamPolicy::Decompressed,
            AudioPolicy::Stream => StreamPolicy::Stream,
        },
        _ => StreamPolicy::Automatic,
    }
}

impl AudioAssets for ProjectAudioAssets<'_> {
    /// The asset root.
    fn root(&self) -> &Path {
        self.context.assets.root()
    }

    /// The project's editor state directory, once a project is open.
    fn backup_directory(&self) -> Option<PathBuf> {
        (!self.context.project_root.as_os_str().is_empty())
            .then(|| project_state_directory(&self.context.project_root))
    }

    /// The identity of the file at a path, if it has a sidecar.
    fn asset_id(&self, relative: &str) -> Option<Guid> {
        let id = self.context.assets.index().id_for(relative);
        id.valid().then_some(id)
    }

    /// The path of an identity, if the project holds it.
    fn asset_path(&self, asset: Guid) -> Option<String> {
        let path = self.context.assets.index().path_for(asset);
        (!path.is_empty()).then(|| path.to_owned())
    }

    /// The path a reference names: the identity's path, else the last known.
    fn resolve(&self, reference: &AssetReference) -> String {
        self.asset_path(reference.asset)
            .unwrap_or_else(|| reference.last_known_path.clone())
    }

    /// Loads a resource through the library.
    fn audio_resource(&mut self, relative: &str) -> Result<AudioResource, String> {
        let library = self
            .context
            .assets
            .library_mut()
            .ok_or_else(|| "The project has no asset library".to_owned())?;
        library
            .audio_resource(relative)
            .map(|value| (*value).clone())
    }

    /// Loads a clip, decoded or streamed as its sidecar and size ask.
    fn audio_clip(&mut self, relative: &str) -> Result<PreviewClip, String> {
        let file = self.context.assets.root().join(relative);
        let requested = requested_policy(&file);
        let library = self
            .context
            .assets
            .library_mut()
            .ok_or_else(|| "The project has no asset library".to_owned())?;
        let info = library.audio_clip_info(relative)?;
        if resolved_stream_policy(requested, &info) == StreamPolicy::Stream {
            return Ok(PreviewClip::Streamed(file));
        }
        library
            .audio_clip(relative)
            .map(|clip| PreviewClip::Decoded((*clip).clone()))
    }

    /// Forgets the file and rescans the assets and the project tree.
    fn saved(&mut self, relative: &str) {
        self.context.assets.forget(relative);
        self.context.assets.rescan();
        self.context.project_tree.scan();
    }
}

/// A console that keeps what it is told until the editor's log can take it.
#[derive(Debug, Default)]
pub struct BufferedConsole {
    /// The lines in the order they were logged.
    lines: Vec<(LogLevel, String)>,
}

impl BufferedConsole {
    /// Moves the lines into the editor's log.
    pub fn flush(self, log: &mut ConsoleLog) {
        for (level, text) in self.lines {
            log.add(level, text);
        }
    }
}

impl Console for BufferedConsole {
    /// Keeps an error line.
    fn error(&mut self, message: &str) {
        self.lines.push((LogLevel::Error, message.to_owned()));
    }

    /// Keeps a warning line.
    fn warning(&mut self, message: &str) {
        self.lines.push((LogLevel::Warning, message.to_owned()));
    }

    /// Keeps a success line.
    fn success(&mut self, message: &str) {
        self.lines.push((LogLevel::Success, message.to_owned()));
    }
}
