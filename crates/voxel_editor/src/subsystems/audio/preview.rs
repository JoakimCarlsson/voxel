//! The editor's own audio mixer for auditioning clips and resources, separate
//! from any scene audio. It opens an output device lazily.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use voxel_audio::{
    Attenuation, Backend, BusInput, BusSettings, Cone, EntryShape, Error, Format, Handle,
    ListenerInput, ObstructionSettings, PlaybackState, ResourceShape, Rolloff, SharedMixer,
    SlotMap, SourceInput, SourcePlay, StreamOpener, UpdateInput, World, WorldConfig, bus_id,
};
use voxel_audio_device::Output;
use voxel_document::{AssetReference, AudioResource, Guid};
use voxel_math::{Basis, Transform, Vec3};

use super::host::{AudioAssets, Console, PreviewClip};

/// Voices the preview mixer can sound at once.
const VOICE_BUDGET: u32 = 8;
/// The master gain while the preview is ducked.
const DUCKED_GAIN: f32 = 0.1;
/// The built-in bus names, master first.
const BUS_NAMES: [&str; 5] = ["master", "music", "effects", "ambient", "ui"];

/// Opens the files the preview world streams, through the device decoders.
struct DecoderOpener;

impl StreamOpener for DecoderOpener {
    /// Opens a file with the decoder for its extension.
    fn open(&mut self, path: &std::path::Path) -> Result<Box<dyn voxel_audio::Stream>, Error> {
        voxel_audio_device::open_stream(path, Format::of(path))
    }
}

/// The world the preview plays in, with the device that renders it.
struct PreviewWorld {
    /// The output device; declared first so it stops before the world goes.
    device: Option<Output>,
    /// The audio world.
    world: World,
    /// The one non-spatial source's handle.
    source: Handle,
    /// The one listener's handle.
    listener: Handle,
    /// The resource the source plays.
    resource: Handle,
    /// The clips loaded for assets, by identity.
    clips: HashMap<Guid, Handle>,
    /// The resources created for assets, by identity.
    resources: HashMap<Guid, Handle>,
    /// The message from when the world was created, empty when it is fine.
    diagnostic: String,
}

/// The editor's audio preview.
pub struct AudioPreview {
    /// The backend a world is created with.
    backend: Backend,
    /// The world, created on first need.
    state: Option<PreviewWorld>,
    /// The playback of the current preview.
    playback: Handle,
    /// The project-relative path of the playing asset.
    relative: String,
    /// The backend message from when the world was created.
    diagnostic: String,
    /// Whether the preview is muted.
    muted: bool,
    /// Whether the preview is ducked.
    ducked: bool,
    /// Whether the silent-preview warning was already given.
    reported: bool,
}

/// Opens the default output device for a mixer that is supplied later.
///
/// Returns the device and the slot to put the mixer in, or the reason no device
/// opened.
fn open_device() -> Result<(Output, Arc<OnceLock<SharedMixer>>), Error> {
    let slot: Arc<OnceLock<SharedMixer>> = Arc::new(OnceLock::new());
    let reader = Arc::clone(&slot);
    let render: voxel_audio_device::Render =
        Box::new(move |output: &mut [f32]| match reader.get() {
            Some(mixer) => {
                mixer.render(output);
            }
            None => output.fill(0.0),
        });
    let device = voxel_audio_device::open("", 0, render)?;
    Ok((device, slot))
}

/// Builds the world, opening a device when the backend asks for one and falling
/// back to the null backend, with a diagnostic, when that fails.
fn create_world(backend: Backend) -> PreviewWorld {
    let mut config = WorldConfig {
        backend,
        sample_rate: 0,
        voice_budget: VOICE_BUDGET,
        command_capacity: 0,
        stream_voices: 0,
        stream_buffer_frames: 0,
        ramp_seconds: 0.0,
    };
    let mut diagnostic = String::new();
    let mut opened = None;
    if backend == Backend::Device {
        match open_device() {
            Ok((device, slot)) => {
                config.sample_rate = device.sample_rate();
                opened = Some((device, slot));
            }
            Err(problem) => {
                diagnostic = problem.message().to_owned();
                config.backend = Backend::Null;
            }
        }
    }
    let world = World::new(config, Box::new(DecoderOpener));
    let mut handles: SlotMap<()> = SlotMap::default();
    let device = opened.map(|(device, slot)| {
        let _ = slot.set(world.mixer());
        device
    });
    PreviewWorld {
        device,
        world,
        source: handles.insert(()),
        listener: handles.insert(()),
        resource: Handle::default(),
        clips: HashMap::new(),
        resources: HashMap::new(),
        diagnostic,
    }
}

/// Returns the clip handle of an asset, loading it on first use.
fn clip_handle(
    audio: &mut PreviewWorld,
    assets: &mut dyn AudioAssets,
    reference: &AssetReference,
) -> Result<Handle, String> {
    if !reference.asset.valid() {
        return Ok(Handle::default());
    }
    if let Some(known) = audio.clips.get(&reference.asset) {
        return Ok(*known);
    }
    let path = assets.resolve(reference);
    let loaded = match assets.audio_clip(&path)? {
        PreviewClip::Decoded(clip) => audio.world.add_clip(clip),
        PreviewClip::Streamed(file) => audio
            .world
            .add_streaming_clip(&file)
            .map_err(|problem| problem.message().to_owned())?,
    };
    audio.clips.insert(reference.asset, loaded);
    Ok(loaded)
}

/// Returns the shape the selector reads of an authored resource.
fn resource_shape(asset: &AudioResource) -> ResourceShape {
    ResourceShape {
        mode: asset.mode,
        avoid_recent: asset.avoid_recent,
        gain: asset.gain,
        pitch: asset.pitch,
        entries: asset
            .entries
            .iter()
            .map(|entry| EntryShape {
                weight: entry.weight,
                gain: entry.gain,
            })
            .collect(),
    }
}

/// Returns the resource handle of an asset, creating the resource and loading
/// its clips on first use. An empty reference gives the invalid handle.
fn resource_handle(
    audio: &mut PreviewWorld,
    assets: &mut dyn AudioAssets,
    reference: &AssetReference,
) -> Result<Handle, String> {
    if !reference.asset.valid() {
        return Ok(Handle::default());
    }
    if let Some(known) = audio.resources.get(&reference.asset) {
        return Ok(*known);
    }
    let path = assets.resolve(reference);
    let created = if path.ends_with(".audio") {
        let asset = assets.audio_resource(&path)?;
        let mut clips = Vec::with_capacity(asset.entries.len());
        for entry in &asset.entries {
            clips.push(clip_handle(audio, assets, &entry.clip)?);
        }
        audio.world.add_resource(resource_shape(&asset), &clips)
    } else {
        let clip = clip_handle(audio, assets, reference)?;
        audio.world.add_clip_resource(clip)
    };
    audio.resources.insert(reference.asset, created);
    Ok(created)
}

/// Returns the pose every preview object has: the origin, unrotated.
fn origin_pose() -> Transform {
    Transform {
        basis: Basis::IDENTITY,
        origin: Vec3::default(),
    }
}

/// Returns the built-in buses at their rest settings, master first.
fn rest_buses() -> Vec<BusInput> {
    BUS_NAMES
        .iter()
        .map(|name| BusInput {
            id: bus_id(name.as_bytes()),
            settings: BusSettings::default(),
        })
        .collect()
}

/// Returns the attenuation an authored source has by default.
fn default_attenuation() -> Attenuation {
    Attenuation {
        rolloff: Rolloff::InverseDistance,
        minimum_distance: 1.0,
        maximum_distance: 100.0,
    }
}

/// Returns the cone an authored source has by default: all around.
fn default_cone() -> Cone {
    Cone {
        inner_degrees: 360.0,
        outer_degrees: 360.0,
        outer_gain: 0.0,
    }
}

impl PreviewWorld {
    /// Advances the world, with the one source and one listener at the origin.
    fn tick(&mut self, delta_seconds: f32) {
        let source = SourceInput {
            handle: self.source,
            enabled: true,
            looping: false,
            spatial: false,
            doppler: false,
            occlusion_enabled: true,
            bus: bus_id(b"effects"),
            priority: 0,
            attenuation: default_attenuation(),
            cone: default_cone(),
            doppler_scale: 1.0,
            transform: origin_pose(),
            previous_origin: Vec3::default(),
            velocity: Vec3::default(),
            velocity_supplied: false,
            has_previous: false,
            obstruction: 0.0,
            smoothed_obstruction: 0.0,
        };
        let listener = ListenerInput {
            handle: self.listener,
            enabled: true,
            gain: 1.0,
            transform: origin_pose(),
            previous_origin: Vec3::default(),
            velocity: Vec3::default(),
            velocity_supplied: false,
            has_previous: false,
        };
        let buses = rest_buses();
        let input = UpdateInput {
            delta: delta_seconds,
            sources: &[source],
            listeners: &[listener],
            active_listener: self.listener,
            zones: &[],
            buses: &buses,
            default_environment: voxel_audio::Environment::default(),
            obstruction: ObstructionSettings {
                enabled: false,
                queries_per_frame: 0,
                maximum_distance: 0.0,
                attack_seconds: 0.0,
                release_seconds: 0.0,
                direct_gain: 1.0,
                low_pass: 1.0,
            },
            buses_dirty: false,
        };
        let _ = self.world.update(&input);
    }

    /// Starts the source playing its resource at full gain.
    fn start(&mut self) -> Handle {
        let play = SourcePlay {
            source: self.source,
            resource: self.resource,
            bus: bus_id(b"effects"),
            looping: false,
            spatial: false,
            doppler: false,
            doppler_scale: 1.0,
            gain: 1.0,
            pitch: 1.0,
            priority: 0,
            reverb_send: 0.0,
            attenuation: default_attenuation(),
            cone: default_cone(),
            transform: origin_pose(),
        };
        self.world.play_source(&play, 0)
    }
}

impl Default for AudioPreview {
    /// An idle preview with an output device backend.
    fn default() -> Self {
        Self::new(Backend::Device)
    }
}

impl AudioPreview {
    /// Constructs an idle preview; no audio world exists until first needed.
    /// `backend` is what the world is created with: [`Backend::Device`] for the
    /// editor, [`Backend::Null`] to open no device.
    pub fn new(backend: Backend) -> Self {
        Self {
            backend,
            state: None,
            playback: Handle::default(),
            relative: String::new(),
            diagnostic: String::new(),
            muted: false,
            ducked: false,
            reported: false,
        }
    }

    /// Returns the audio world, creating it with a listener and one non-spatial
    /// source on first use.
    fn world(&mut self) -> &mut PreviewWorld {
        let backend = self.backend;
        let created = self.state.get_or_insert_with(|| create_world(backend));
        self.diagnostic.clone_from(&created.diagnostic);
        created
    }

    /// Plays the asset at a project-relative path, logging an error when it has
    /// no `.meta` sidecar.
    pub fn play_path(
        &mut self,
        assets: &mut dyn AudioAssets,
        console: &mut dyn Console,
        relative: &str,
    ) {
        let Some(asset) = assets.asset_id(relative) else {
            console.error(&format!("No .meta sidecar for {relative}"));
            return;
        };
        self.play(
            assets,
            console,
            &AssetReference {
                asset,
                last_known_path: relative.to_owned(),
            },
        );
    }

    /// Stops any current preview and plays the clip or resource a reference
    /// names; failures are logged to the console.
    pub fn play(
        &mut self,
        assets: &mut dyn AudioAssets,
        console: &mut dyn Console,
        reference: &AssetReference,
    ) {
        self.world();
        self.stop();
        let started = self.begin(assets, reference);
        let Some(audio) = self.state.as_mut() else {
            return;
        };
        match started {
            Err(problem) => {
                console.error(&problem);
                self.relative.clear();
                self.playback = Handle::default();
                return;
            }
            Ok(None) => {
                console.error(&format!(
                    "Nothing to preview in {}",
                    reference.last_known_path
                ));
                return;
            }
            Ok(Some(handle)) => {
                self.playback = handle;
                self.relative = assets.resolve(reference);
            }
        }
        if !self.reported && audio.world.config().backend != Backend::Device {
            self.reported = true;
            console.warning(&format!("Audio preview is silent: {}", audio.diagnostic));
        }
    }

    /// Loads the asset and starts it: `Ok(None)` when it names nothing to play.
    fn begin(
        &mut self,
        assets: &mut dyn AudioAssets,
        reference: &AssetReference,
    ) -> Result<Option<Handle>, String> {
        let Some(audio) = self.state.as_mut() else {
            return Ok(None);
        };
        let resource = resource_handle(audio, assets, reference)?;
        if !resource.is_valid() {
            return Ok(None);
        }
        audio.resource = resource;
        Ok(Some(audio.start()))
    }

    /// Stops all preview playback.
    pub fn stop(&mut self) {
        let Some(audio) = self.state.as_mut() else {
            return;
        };
        audio.world.stop_all();
        audio.tick(0.0);
        self.playback = Handle::default();
        self.relative.clear();
    }

    /// Stops playback and destroys the audio world so the device is released.
    pub fn forget(&mut self) {
        self.stop();
        self.state = None;
        self.reported = false;
    }

    /// Tells whether a preview voice is currently playing.
    pub fn playing(&self) -> bool {
        let Some(audio) = self.state.as_ref() else {
            return false;
        };
        self.playback.is_valid()
            && audio.world.status(self.playback).state == PlaybackState::Playing
    }

    /// Returns the project-relative path of the playing asset, or empty.
    pub fn source(&self) -> &str {
        &self.relative
    }

    /// Returns the audio backend's message from when the world was created.
    pub fn diagnostic(&self) -> &str {
        &self.diagnostic
    }

    /// Returns the name of the output device the world plays on, if it has one.
    pub fn device_name(&self) -> Option<&str> {
        self.state
            .as_ref()
            .and_then(|audio| audio.device.as_ref())
            .map(Output::name)
    }

    /// Tells whether the world exists.
    pub fn has_world(&self) -> bool {
        self.state.is_some()
    }

    /// Returns the backend the world is running on, once it exists.
    pub fn active_backend(&self) -> Option<Backend> {
        self.state
            .as_ref()
            .map(|audio| audio.world.config().backend)
    }

    /// Mutes or unmutes the preview.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Tells whether the preview is muted.
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// Lowers the preview volume, as while the game is running.
    pub fn set_ducked(&mut self, ducked: bool) {
        self.ducked = ducked;
    }

    /// Tells whether the preview is ducked.
    pub fn ducked(&self) -> bool {
        self.ducked
    }

    /// Returns the master gain the mute and duck flags ask for.
    pub fn target_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else if self.ducked {
            DUCKED_GAIN
        } else {
            1.0
        }
    }

    /// Returns the master gain the world currently has, once it exists.
    pub fn master_gain(&self) -> Option<f32> {
        self.state.as_ref().map(|audio| audio.world.master_gain())
    }

    /// Applies mute and duck gain, advances the mixer and drops finished
    /// playback.
    pub fn update(&mut self, delta_seconds: f32) {
        let gain = self.target_gain();
        let Some(audio) = self.state.as_mut() else {
            return;
        };
        audio.world.set_master_gain(gain);
        audio.tick(delta_seconds);
        if self.playback.is_valid() {
            let state = audio.world.status(self.playback).state;
            if state != PlaybackState::Playing && state != PlaybackState::Paused {
                self.playback = Handle::default();
                self.relative.clear();
            }
        }
    }

    /// Runs the per-frame hook: ducks the preview while the game runs and
    /// advances the mixer.
    pub fn frame(&mut self, game_running: bool, delta_seconds: f32) {
        self.set_ducked(game_running);
        self.update(delta_seconds);
    }

    /// Releases the audio world when the project changes.
    pub fn project_changed(&mut self) {
        self.forget();
    }

    /// Stops preview playback when a document closes.
    pub fn document_closed(&mut self) {
        self.stop();
    }
}

/// Returns the process-wide audio preview.
pub fn audio_preview() -> &'static Mutex<AudioPreview> {
    static PREVIEW: OnceLock<Mutex<AudioPreview>> = OnceLock::new();
    PREVIEW.get_or_init(|| Mutex::new(AudioPreview::default()))
}

/// Runs a closure with the process-wide audio preview locked, recovering it if
/// a panic poisoned the lock.
pub fn with_audio_preview<T>(action: impl FnOnce(&mut AudioPreview) -> T) -> T {
    let mut guard = audio_preview()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    action(&mut guard)
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! Fakes the audio tests share.

    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use voxel_audio::{Tone, tone};
    use voxel_document::{AssetReference, AudioResource, Guid};

    use super::super::host::{AudioAssets, Console, PreviewClip};

    /// A console that records what it was told.
    #[derive(Default)]
    pub struct Recorder {
        /// Errors logged.
        pub errors: Vec<String>,
        /// Warnings logged.
        pub warnings: Vec<String>,
        /// Successes logged.
        pub successes: Vec<String>,
    }

    impl Console for Recorder {
        /// Records an error.
        fn error(&mut self, message: &str) {
            self.errors.push(message.to_owned());
        }
        /// Records a warning.
        fn warning(&mut self, message: &str) {
            self.warnings.push(message.to_owned());
        }
        /// Records a success.
        fn success(&mut self, message: &str) {
            self.successes.push(message.to_owned());
        }
    }

    /// Assets held in memory: ids by path, resources, and a tone for every clip.
    pub struct FakeAssets {
        /// The root directory.
        pub root: PathBuf,
        /// Identities by path.
        pub ids: HashMap<String, Guid>,
        /// Resources by path.
        pub resources: HashMap<String, AudioResource>,
        /// Paths saved so far.
        pub saved: Vec<String>,
    }

    impl FakeAssets {
        /// Creates assets under a root directory.
        pub fn new(root: &Path) -> Self {
            Self {
                root: root.to_path_buf(),
                ids: HashMap::new(),
                resources: HashMap::new(),
                saved: Vec::new(),
            }
        }

        /// Registers a path and returns its new identity.
        pub fn add(&mut self, path: &str) -> Guid {
            let id = Guid::generate();
            self.ids.insert(path.to_owned(), id);
            id
        }
    }

    impl AudioAssets for FakeAssets {
        /// The root.
        fn root(&self) -> &Path {
            &self.root
        }
        /// No backups.
        fn backup_directory(&self) -> Option<PathBuf> {
            None
        }
        /// Looks up the identity.
        fn asset_id(&self, relative: &str) -> Option<Guid> {
            self.ids.get(relative).copied()
        }
        /// Looks up the path.
        fn asset_path(&self, asset: Guid) -> Option<String> {
            self.ids
                .iter()
                .find(|(_, id)| **id == asset)
                .map(|(path, _)| path.clone())
        }
        /// The path of the identity, else the last known path.
        fn resolve(&self, reference: &AssetReference) -> String {
            self.asset_path(reference.asset)
                .unwrap_or_else(|| reference.last_known_path.clone())
        }
        /// Returns the registered resource.
        fn audio_resource(&mut self, relative: &str) -> Result<AudioResource, String> {
            self.resources
                .get(relative)
                .cloned()
                .ok_or_else(|| format!("no resource {relative}"))
        }
        /// A tenth of a second of tone.
        fn audio_clip(&mut self, _relative: &str) -> Result<PreviewClip, String> {
            Ok(PreviewClip::Decoded(tone(&Tone {
                frequency_hz: 440.0,
                seconds: 0.1,
                sample_rate: 0,
                channels: 1,
            })))
        }
        /// Records the save.
        fn saved(&mut self, relative: &str) {
            self.saved.push(relative.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{FakeAssets, Recorder};
    use super::*;

    /// Mute, duck and the shared preview are settable without a world.
    #[test]
    fn flags_and_idle_state() {
        let mut preview = AudioPreview::new(Backend::Null);
        assert!(!preview.playing());
        preview.set_muted(true);
        assert!(preview.muted());
        preview.set_muted(false);
        preview.set_ducked(true);
        assert!(preview.ducked());
        preview.set_ducked(false);
        preview.update(0.016);
        preview.project_changed();
        preview.document_closed();
        assert!(!preview.has_world());
        with_audio_preview(|shared| {
            assert!(!shared.playing());
            shared.set_muted(true);
            assert!(shared.muted());
            shared.set_muted(false);
        });
    }

    /// Mute wins over duck, and the world follows on the next update.
    #[test]
    fn gain_follows_mute_and_duck() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        assets.add("a.wav");
        preview.play_path(&mut assets, &mut console, "a.wav");
        preview.update(0.0);
        assert_eq!(preview.master_gain(), Some(1.0));
        preview.set_ducked(true);
        preview.update(0.0);
        assert_eq!(preview.master_gain(), Some(DUCKED_GAIN));
        preview.set_muted(true);
        preview.update(0.0);
        assert_eq!(preview.master_gain(), Some(0.0));
        preview.frame(false, 0.0);
        assert!(!preview.ducked());
    }

    /// A path without a sidecar logs an error and makes no world.
    #[test]
    fn unknown_path_is_an_error() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        preview.play_path(&mut assets, &mut console, "missing.wav");
        assert_eq!(console.errors, vec!["No .meta sidecar for missing.wav"]);
        assert!(!preview.has_world());
    }

    /// A reference to nothing logs the path it carried.
    #[test]
    fn empty_reference_has_nothing_to_preview() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        preview.play(
            &mut assets,
            &mut console,
            &AssetReference {
                asset: Guid::NONE,
                last_known_path: "gone.wav".to_owned(),
            },
        );
        assert_eq!(console.errors, vec!["Nothing to preview in gone.wav"]);
        assert!(!preview.playing());
    }

    /// A clip plays, warns once that the null backend is silent, and ends.
    #[test]
    fn clip_plays_and_finishes() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        assets.add("step.wav");
        preview.play_path(&mut assets, &mut console, "step.wav");
        assert!(console.errors.is_empty());
        assert_eq!(console.warnings.len(), 1);
        assert!(console.warnings[0].starts_with("Audio preview is silent"));
        preview.update(0.0);
        assert!(preview.playing());
        assert_eq!(preview.source(), "step.wav");
        preview.play_path(&mut assets, &mut console, "step.wav");
        assert_eq!(console.warnings.len(), 1);
        for _ in 0..20 {
            preview.update(0.05);
        }
        assert!(!preview.playing());
        assert_eq!(preview.source(), "");
    }

    /// Stop ends playback and forget drops the world.
    #[test]
    fn stop_and_forget() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        assets.add("step.wav");
        preview.play_path(&mut assets, &mut console, "step.wav");
        preview.update(0.0);
        assert!(preview.playing());
        preview.stop();
        assert!(!preview.playing());
        preview.forget();
        assert!(!preview.has_world());
    }

    /// An `.audio` resource plays through its entries' clips.
    #[test]
    fn resource_plays_its_clip() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        let clip = assets.add("step.wav");
        assets.add("steps.audio");
        let mut resource = AudioResource::default();
        resource.entries.push(voxel_document::AudioEntry {
            id: Guid::generate(),
            clip: AssetReference {
                asset: clip,
                last_known_path: "step.wav".to_owned(),
            },
            weight: 1.0,
            gain: 1.0,
        });
        assets.resources.insert("steps.audio".to_owned(), resource);
        preview.play_path(&mut assets, &mut console, "steps.audio");
        assert!(console.errors.is_empty());
        preview.update(0.0);
        assert!(preview.playing());
        assert_eq!(preview.source(), "steps.audio");
    }

    /// A resource that cannot load logs the loader's message and clears state.
    #[test]
    fn load_failure_is_logged() {
        let mut preview = AudioPreview::new(Backend::Null);
        let mut assets = FakeAssets::new(std::path::Path::new("."));
        let mut console = Recorder::default();
        assets.add("broken.audio");
        preview.play_path(&mut assets, &mut console, "broken.audio");
        assert_eq!(console.errors, vec!["no resource broken.audio"]);
        assert_eq!(preview.source(), "");
        assert!(!preview.playing());
    }
}
