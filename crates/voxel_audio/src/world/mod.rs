//! The audio world: clips, resources and playbacks, the voices they occupy in
//! the mixer, streamed decoding, environment and mix blending, and the
//! per-frame update that ties them together.
//!
//! Sources, listeners, zones and buses are authored by the caller and handed
//! to [`World::update`] as snapshots each frame; the world owns everything
//! that happens as a result.

mod clips;
mod environment;
mod input;
mod obstruction;
mod playback;
mod update;
mod voices;

use std::path::Path;
use std::sync::Arc;

use crate::clip::{Clip, ClipInfo, DEFAULT_SAMPLE_RATE, Format};
use crate::error::Error;
use crate::handle::{Handle, SlotMap};
use crate::mix::Mix;
use crate::mixer::{Command, DEFAULT_VOICE_BUDGET, Mixer, MixerConfig, SharedMixer};
use crate::reverb::ReverbSettings;
use crate::selector::{ResourceShape, Selector};
use crate::stream::{Stream, StreamRing};
use crate::wav::WavStream;
use crate::zone::Environment;

pub use input::{
    BusInput, ListenerInput, ListenerOutput, ObstructionQuery, ObstructionSettings, OneShot,
    SourceInput, SourceOutput, SourcePlay, UpdateInput, UpdateOutput, ZoneInput,
};

/// How many mix buses the mixer has.
pub const BUS_CAPACITY: u32 = 32;

/// A playback quieter than this is inaudible for statistics and obstruction.
const MINIMUM_AUDIBLE_GAIN: f32 = 0.0005;

/// The seed of a resource's selector.
const SELECTOR_SEED: u64 = 0x243F_6A88_85A3_08D3;

/// Where the mixer's output goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// Nowhere: the world advances the mixer itself as time passes.
    Null,
    /// To the caller, which pulls it with [`World::render`].
    Offline,
    /// To an audio device that pulls the mixer from its own thread.
    Device,
}

/// How a world is sized.
#[derive(Clone, Copy, Debug)]
pub struct WorldConfig {
    /// Where the output goes.
    pub backend: Backend,
    /// The output sample rate; zero means the default.
    pub sample_rate: u32,
    /// How many voices can sound at once; zero means the default.
    pub voice_budget: u32,
    /// How many mixer commands can be queued; at least 16.
    pub command_capacity: u32,
    /// How many streamed playbacks can sound at once.
    pub stream_voices: u32,
    /// How many frames each stream ring holds; at least 1024.
    pub stream_buffer_frames: u32,
    /// How long gain changes take to settle, in seconds.
    pub ramp_seconds: f32,
}

impl Default for WorldConfig {
    /// A silent world at the default rate and voice budget.
    fn default() -> Self {
        Self {
            backend: Backend::Null,
            sample_rate: DEFAULT_SAMPLE_RATE,
            voice_budget: DEFAULT_VOICE_BUDGET,
            command_capacity: 1024,
            stream_voices: 4,
            stream_buffer_frames: 16_384,
            ramp_seconds: 0.02,
        }
    }
}

impl WorldConfig {
    /// Raises zero and too-small fields to their defaults and minimums.
    pub fn normalized(mut self) -> Self {
        if self.sample_rate == 0 {
            self.sample_rate = DEFAULT_SAMPLE_RATE;
        }
        if self.voice_budget == 0 {
            self.voice_budget = DEFAULT_VOICE_BUDGET;
        }
        if self.command_capacity < 16 {
            self.command_capacity = 16;
        }
        if self.stream_buffer_frames < 1024 {
            self.stream_buffer_frames = 1024;
        }
        self
    }
}

/// Counters the world keeps for diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Sources alive at the last update.
    pub sources: usize,
    /// Playbacks alive.
    pub voices: usize,
    /// Playbacks that are audible.
    pub audible_voices: usize,
    /// Playbacks without a mixer voice.
    pub virtual_voices: usize,
    /// Voices taken from quieter playbacks.
    pub stolen_voices: usize,
    /// Mixer commands dropped because the queue was full.
    pub dropped_commands: usize,
    /// Obstruction queries scheduled at the last update.
    pub obstruction_queries: usize,
    /// Frames the mixer has rendered.
    pub rendered_frames: u64,
}

/// Where a playback is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// The handle names no playback, finished or live.
    Invalid,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Done, or stopped.
    Finished,
}

/// What can be said about a playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackStatus {
    /// The state.
    pub state: PlaybackState,
    /// Whether it has no mixer voice.
    pub virtualized: bool,
    /// The position in source frames.
    pub position: i64,
}

/// Opens streams for the files the world plays from disk.
pub trait StreamOpener: Send {
    /// Opens the file at `path` for streaming decode.
    fn open(&mut self, path: &Path) -> Result<Box<dyn Stream>, Error>;
}

/// Opens WAV files, and reports that no other format can be streamed.
pub struct WavOpener;

impl StreamOpener for WavOpener {
    /// Opens a WAV file; any other format is not available.
    fn open(&mut self, path: &Path) -> Result<Box<dyn Stream>, Error> {
        match Format::of(path) {
            Format::Wav => Ok(Box::new(WavStream::open(path)?)),
            Format::Unknown => Err(unsupported(path)),
            other => Err(cannot_stream(other)),
        }
    }
}

/// The error for a file that is not audio.
pub fn unsupported(path: &Path) -> Error {
    Error::new(format!(
        "unsupported audio file {}",
        path.to_string_lossy().replace('\\', "/")
    ))
}

/// The error for a format this build cannot decode.
pub fn cannot_stream(format: Format) -> Error {
    Error::new(format!(
        "this build cannot stream {}: configure the engine with VOXEL_ENABLE_AUDIO=ON",
        format.key()
    ))
}

/// One registered clip, its stream state and the voices using it.
struct ClipSlot {
    /// The decoded samples; none for a streamed clip.
    clip: Option<Arc<Clip>>,
    /// The shape of the clip.
    info: ClipInfo,
    /// The file of a streamed clip.
    path: std::path::PathBuf,
    /// Whether the clip streams from `path`.
    streaming: bool,
    /// How many playbacks hold the clip.
    outstanding: i32,
    /// Whether it was destroyed and awaits the end of its playbacks.
    doomed: bool,
}

/// A resource, the clips behind its entries and its selector.
struct ResourceSlot {
    /// What selection reads of the resource.
    shape: ResourceShape,
    /// The clip of each entry.
    clips: Vec<Handle>,
    /// The selection state.
    selector: Selector,
    /// Whether the resource is one clip played as is.
    single: bool,
}

/// The live state of one playback, bound to a mixer voice while audible.
struct PlaybackSlot {
    /// The source it plays for; invalid for a one-shot.
    source: Handle,
    /// The clip.
    clip: Handle,
    /// The bus identifier.
    bus: u32,
    /// The mixer voice.
    voice: u32,
    /// The use of the voice.
    generation: u32,
    /// Whether it wraps.
    looping: bool,
    /// Whether it is paused.
    paused: bool,
    /// Whether it is done.
    finished: bool,
    /// Whether it has no voice because the budget is spent.
    virtualized: bool,
    /// Whether it holds a voice now.
    has_voice: bool,
    /// Whether it is positioned in the world.
    spatial: bool,
    /// Whether Doppler shifts its pitch.
    doppler: bool,
    /// The Doppler exaggeration.
    doppler_scale: f32,
    /// The gain before spatialisation.
    gain: f32,
    /// The pitch ratio before Doppler.
    pitch: f32,
    /// The reverb send.
    reverb_send: f32,
    /// The priority when voices are scarce.
    priority: i32,
    /// The clock frame at which it begins.
    start: i64,
    /// The distance model.
    attenuation: crate::spatial::Attenuation,
    /// The directional cone.
    cone: crate::spatial::Cone,
    /// The pose.
    transform: voxel_math::Transform,
    /// The velocity.
    velocity: voxel_math::Vec3,
    /// The position in source frames.
    position: f64,
    /// How loud it is.
    audibility: f32,
    /// The targets sent to the mixer.
    parameters: crate::mixer::VoiceParameters,
    /// The decoder of a streamed playback.
    stream: Option<Box<dyn Stream>>,
    /// The ring a streamed playback fills.
    ring: usize,
    /// Whether it holds a ring.
    has_ring: bool,
}

/// Ownership of one mixer voice.
#[derive(Clone, Copy, Default)]
struct VoiceSlot {
    /// The playback using the voice.
    owner: Handle,
    /// Whether the voice is taken.
    used: bool,
}

/// An audio world.
pub struct World {
    /// The normalised configuration.
    config: WorldConfig,
    /// The registered clips.
    clips: SlotMap<ClipSlot>,
    /// The registered resources.
    resources: SlotMap<ResourceSlot>,
    /// The playbacks.
    playbacks: SlotMap<PlaybackSlot>,
    /// Who owns each mixer voice.
    voices: Vec<VoiceSlot>,
    /// The stream rings.
    rings: Vec<Arc<StreamRing>>,
    /// Which rings are in use.
    ring_busy: Vec<bool>,
    /// Scratch for decoding a stream into a ring.
    stream_scratch: Vec<f32>,
    /// The generation the next voice use gets.
    next_generation: u32,
    /// The identifier of the master bus.
    master: u32,
    /// The identifier of the ambient bus.
    ambient: u32,
    /// The mixer.
    mixer: SharedMixer,
    /// Opens streams.
    opener: Box<dyn StreamOpener>,
    /// The environment currently applied.
    environment: Environment,
    /// The last reverb sent to the mixer.
    published_reverb: ReverbSettings,
    /// Playbacks that finished at the last update.
    finished: Vec<Handle>,
    /// The playbacks as of the last update, in handle order.
    live: Vec<Handle>,
    /// The obstruction queries scheduled at the last update.
    queries: Vec<ObstructionQuery>,
    /// Where the rotating query schedule resumes.
    query_cursor: usize,
    /// Counters.
    stats: Stats,
    /// The world's master gain.
    master_gain: f32,
    /// Whether the world is suspended.
    suspended: bool,
    /// Whether bus settings must be sent to the mixer.
    buses_dirty: bool,
    /// The mix being left.
    mix_from: Mix,
    /// The mix being reached.
    mix_to: Mix,
    /// The mix applied now.
    mix_now: Mix,
    /// How long the blend takes.
    mix_seconds: f32,
    /// How long the blend has run.
    mix_elapsed: f32,
    /// Whether a blend is running.
    mix_running: bool,
}

impl World {
    /// Creates a world with the configuration, which is normalised.
    pub fn new(config: WorldConfig, opener: Box<dyn StreamOpener>) -> Self {
        let config = config.normalized();
        let mixer = Arc::new(Mixer::new(&MixerConfig {
            sample_rate: config.sample_rate,
            voice_budget: config.voice_budget,
            bus_capacity: BUS_CAPACITY,
            command_capacity: config.command_capacity,
            ramp_seconds: config.ramp_seconds,
        }));
        let rings = (0..config.stream_voices as usize)
            .map(|slot| Arc::new(StreamRing::new(slot, 1, 0)))
            .collect();
        Self {
            config,
            clips: SlotMap::default(),
            resources: SlotMap::default(),
            playbacks: SlotMap::default(),
            voices: vec![VoiceSlot::default(); config.voice_budget as usize],
            rings,
            ring_busy: vec![false; config.stream_voices as usize],
            stream_scratch: vec![0.0; config.stream_buffer_frames as usize * 2],
            next_generation: 1,
            master: crate::units::bus_id(b"master"),
            ambient: crate::units::bus_id(b"ambient"),
            mixer,
            opener,
            environment: Environment::default(),
            published_reverb: ReverbSettings::default(),
            finished: Vec::new(),
            live: Vec::new(),
            queries: Vec::new(),
            query_cursor: 0,
            stats: Stats::default(),
            master_gain: 1.0,
            suspended: false,
            buses_dirty: true,
            mix_from: Mix::default(),
            mix_to: Mix::default(),
            mix_now: Mix::default(),
            mix_seconds: 0.0,
            mix_elapsed: 0.0,
            mix_running: false,
        }
    }

    /// The normalised configuration.
    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    /// The mixer, for the thread that renders.
    pub fn mixer(&self) -> SharedMixer {
        Arc::clone(&self.mixer)
    }

    /// Frames the mixer has rendered, the clock playbacks are scheduled on.
    pub fn clock(&self) -> i64 {
        self.mixer.clock()
    }

    /// The counters, with the mixer's frame count brought up to date.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The environment currently applied.
    pub fn environment(&self) -> &Environment {
        &self.environment
    }

    /// Restores an environment, marking the buses for resending.
    pub fn reset_environment(&mut self, environment: Environment) {
        self.environment = environment;
        self.buses_dirty = true;
    }

    /// The master gain.
    pub fn master_gain(&self) -> f32 {
        self.master_gain
    }

    /// Sets the master gain, floored at zero.
    pub fn set_master_gain(&mut self, gain: f32) {
        self.master_gain = voxel_math::max(gain, 0.0);
    }

    /// Whether the world is suspended.
    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Suspends or resumes the world.
    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    /// Renders interleaved stereo and returns the frames written.
    pub fn render(&mut self, output: &mut [f32]) -> usize {
        let frames = self.mixer.render(output);
        self.stats.rendered_frames = self.mixer.rendered_frames();
        frames
    }

    /// Sends a command to the mixer, counting it dropped when the queue is full.
    fn push(&mut self, command: Command) {
        if !self.mixer.submit(command) {
            self.stats.dropped_commands += 1;
        }
    }
}
