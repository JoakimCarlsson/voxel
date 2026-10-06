//! The mixer: voices that play clips or streams, summed through buses and a
//! reverb into stereo. Control threads send commands and read events through
//! lock-free queues; one thread at a time renders.

use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use voxel_math::clamp;

use crate::clip::{Clip, DEFAULT_SAMPLE_RATE};
use crate::queue::Queue;
use crate::reverb::{Reverb, ReverbSettings};
use crate::stream::{StereoFrame, StreamRing};

/// Frames rendered per block.
const BLOCK_FRAMES: usize = 256;

/// Channels of the output.
pub const CHANNELS: usize = 2;

/// Voices a mixer has when none is requested.
pub const DEFAULT_VOICE_BUDGET: u32 = 64;

/// The settings of one mix bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusSettings {
    /// The linear gain.
    pub gain: f32,
    /// Whether the bus is silent.
    pub muted: bool,
    /// The low-pass cutoff in `[0, 1]`, one being open.
    pub low_pass: f32,
    /// The level added to the reverb send.
    pub reverb_send: f32,
}

impl Default for BusSettings {
    /// Unity gain, unmuted, open filter, no send.
    fn default() -> Self {
        Self {
            gain: 1.0,
            muted: false,
            low_pass: 1.0,
            reverb_send: 0.0,
        }
    }
}

/// The per-voice targets the mixer ramps toward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceParameters {
    /// The target left gain.
    pub gain_left: f32,
    /// The target right gain.
    pub gain_right: f32,
    /// The playback rate ratio.
    pub rate: f32,
    /// The low-pass cutoff in `[0, 1]`.
    pub low_pass: f32,
    /// The reverb send.
    pub reverb_send: f32,
    /// Whether the voice is positioned, so that its stereo is folded to mono.
    pub spatial: bool,
}

impl Default for VoiceParameters {
    /// Unity gain and rate, open filter, no send, spatial.
    fn default() -> Self {
        Self {
            gain_left: 1.0,
            gain_right: 1.0,
            rate: 1.0,
            low_pass: 1.0,
            reverb_send: 0.0,
            spatial: true,
        }
    }
}

/// What a voice plays.
#[derive(Clone, Debug, Default)]
pub struct VoiceSource {
    /// A decoded clip, played by position.
    pub clip: Option<Arc<Clip>>,
    /// A stream, played from its ring.
    pub ring: Option<Arc<StreamRing>>,
}

/// A request to start a voice.
#[derive(Clone, Debug)]
pub struct Start {
    /// The voice index.
    pub voice: u32,
    /// Identifies this use of the voice, so that late commands can be ignored.
    pub generation: u32,
    /// The bus the voice plays on.
    pub bus: u32,
    /// What to play.
    pub source: VoiceSource,
    /// The sample rate of a streamed source; zero means the mixer's.
    pub source_rate: u32,
    /// Whether to wrap at the end.
    pub looping: bool,
    /// The clock frame at which the voice begins sounding.
    pub start_frame: i64,
    /// The frame to start playing from.
    pub offset: i64,
    /// The initial parameters; gains ramp up from zero.
    pub parameters: VoiceParameters,
}

/// A command from the control thread to the mixer.
#[derive(Clone, Debug)]
pub enum Command {
    /// Starts a voice, replacing any playing on the same index.
    Start(Start),
    /// Changes the targets of a voice.
    Update {
        /// The voice index.
        voice: u32,
        /// The use of the voice this applies to.
        generation: u32,
        /// The bus the voice plays on.
        bus: u32,
        /// Whether to wrap at the end.
        looping: bool,
        /// The new targets.
        parameters: VoiceParameters,
    },
    /// Pauses a voice.
    Pause {
        /// The voice index.
        voice: u32,
        /// The use of the voice this applies to.
        generation: u32,
    },
    /// Resumes a paused voice.
    Resume {
        /// The voice index.
        voice: u32,
        /// The use of the voice this applies to.
        generation: u32,
    },
    /// Stops a voice.
    Stop {
        /// The voice index.
        voice: u32,
        /// The use of the voice this applies to.
        generation: u32,
    },
    /// Stops every voice.
    StopAll,
    /// Replaces the settings of a bus.
    Bus {
        /// The bus index.
        bus: u32,
        /// The new settings.
        settings: BusSettings,
    },
    /// Replaces the reverb shaping.
    Reverb(ReverbSettings),
    /// Sets the master gain target.
    Master(f32),
    /// Silences and freezes every voice, or resumes them.
    Suspend(bool),
}

/// Why a voice stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// It played out.
    Finished,
    /// It was stopped or replaced.
    Released,
}

/// A notice from the mixer that a voice ended, returning what it played.
#[derive(Clone, Debug)]
pub struct Event {
    /// Why the voice ended.
    pub kind: EventKind,
    /// The voice index.
    pub voice: u32,
    /// The use of the voice that ended.
    pub generation: u32,
    /// The voice's source, handed back to the control thread.
    pub source: VoiceSource,
    /// The frame the voice had reached.
    pub position: i64,
}

/// How a mixer is sized.
#[derive(Clone, Copy, Debug)]
pub struct MixerConfig {
    /// The output sample rate.
    pub sample_rate: u32,
    /// How many voices can sound at once.
    pub voice_budget: u32,
    /// How many buses there are.
    pub bus_capacity: u32,
    /// How many commands and events the queues hold.
    pub command_capacity: u32,
    /// How long gain changes take to settle, in seconds.
    pub ramp_seconds: f32,
}

impl Default for MixerConfig {
    /// The engine's defaults.
    fn default() -> Self {
        Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            voice_budget: DEFAULT_VOICE_BUDGET,
            bus_capacity: 32,
            command_capacity: 1024,
            ramp_seconds: 0.02,
        }
    }
}

/// The state of one voice.
#[derive(Clone, Debug, Default)]
struct Voice {
    /// Whether the voice is in use.
    active: bool,
    /// Whether it is paused.
    paused: bool,
    /// Whether it wraps at the end.
    looping: bool,
    /// Whether its start frame has been reached.
    started: bool,
    /// The use of the voice.
    generation: u32,
    /// The bus index.
    bus: u32,
    /// What it plays.
    source: VoiceSource,
    /// The playback position in source frames.
    position: f64,
    /// Source frames per output frame, for a stream.
    rate_scale: f64,
    /// Progress toward the next stream frame.
    stream_fraction: f64,
    /// The previous stream frame, left.
    stream_a_left: f32,
    /// The previous stream frame, right.
    stream_a_right: f32,
    /// The next stream frame, left.
    stream_b_left: f32,
    /// The next stream frame, right.
    stream_b_right: f32,
    /// The clock frame at which it begins sounding.
    start_frame: i64,
    /// The targets.
    target: VoiceParameters,
    /// The values being ramped.
    current: VoiceParameters,
    /// The low-pass state, left.
    low_pass_left: f32,
    /// The low-pass state, right.
    low_pass_right: f32,
}

/// Moves a value toward a target by at most one step; a non-positive step jumps.
fn approach(current: f32, target: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return target;
    }
    let delta = target - current;
    if delta.abs() <= step {
        return target;
    }
    current + if delta > 0.0 { step } else { -step }
}

/// A linearly interpolated sample averaged over all channels.
fn clip_frame_mono(clip: &Clip, position: f64) -> f32 {
    let index = position as i64;
    let fraction = (position - index as f64) as f32;
    let mut first = 0.0_f32;
    let mut second = 0.0_f32;
    for channel in 0..clip.channels() {
        first += clip.sample(index, channel);
        second += clip.sample(index + 1, channel);
    }
    let scale = 1.0 / clip.channels() as f32;
    ((first * (1.0 - fraction)) + (second * fraction)) * scale
}

/// A linearly interpolated sample of one channel, clamped to the last channel.
fn clip_frame_channel(clip: &Clip, position: f64, channel: u32) -> f32 {
    let index = position as i64;
    let fraction = (position - index as f64) as f32;
    let source = if channel < clip.channels() {
        channel
    } else {
        clip.channels() - 1
    };
    (clip.sample(index, source) * (1.0 - fraction)) + (clip.sample(index + 1, source) * fraction)
}

/// The part of the mixer only the rendering thread touches.
struct Core {
    /// The output sample rate.
    sample_rate: u32,
    /// The gain change per frame, or zero for none.
    ramp: f32,
    /// The voices.
    voices: Vec<Voice>,
    /// The bus settings.
    buses: Vec<BusSettings>,
    /// Per-bus mix of the block being rendered.
    bus_scratch: Vec<f32>,
    /// The low-pass state of each bus, left and right.
    bus_low_pass: Vec<f32>,
    /// The reverb input of the block being rendered.
    reverb_scratch: Vec<f32>,
    /// The reverberator.
    reverb: Reverb,
    /// The reverb shaping.
    reverb_settings: ReverbSettings,
    /// The master gain target.
    master_gain: f32,
    /// The master gain being ramped.
    master_current: f32,
    /// Whether voices are frozen.
    suspended: bool,
}

/// A mixer shared between the control thread and the rendering thread.
pub struct Mixer {
    /// Commands from the control thread.
    commands: Queue<Command>,
    /// Events to the control thread.
    events: Queue<Event>,
    /// The rendering state.
    core: Mutex<Core>,
    /// The output sample rate.
    sample_rate: u32,
    /// The number of voices.
    voice_capacity: usize,
    /// Frames rendered so far, the clock voices are scheduled against.
    clock: AtomicI64,
    /// Voices that were audible in the last block.
    active: AtomicUsize,
    /// Frames rendered so far, counted for statistics.
    rendered: AtomicU64,
}

impl Mixer {
    /// Creates a mixer; zero sizes become the smallest usable ones.
    pub fn new(config: &MixerConfig) -> Self {
        let sample_rate = if config.sample_rate == 0 {
            DEFAULT_SAMPLE_RATE
        } else {
            config.sample_rate
        };
        let voices = config.voice_budget.max(1) as usize;
        let buses = config.bus_capacity.max(1) as usize;
        let ramp = if config.ramp_seconds <= 0.0 {
            0.0
        } else {
            1.0 / (config.ramp_seconds * sample_rate as f32)
        };
        let mut reverb = Reverb::default();
        reverb.resize(sample_rate);
        let reverb_settings = ReverbSettings::default();
        reverb.configure(&reverb_settings);
        let core = Core {
            sample_rate,
            ramp,
            voices: vec![Voice::default(); voices],
            buses: vec![BusSettings::default(); buses],
            bus_scratch: vec![0.0; buses * CHANNELS * BLOCK_FRAMES],
            bus_low_pass: vec![0.0; buses * CHANNELS],
            reverb_scratch: vec![0.0; BLOCK_FRAMES],
            reverb,
            reverb_settings,
            master_gain: 1.0,
            master_current: 1.0,
            suspended: false,
        };
        Self {
            commands: Queue::new(config.command_capacity as usize),
            events: Queue::new(config.command_capacity as usize),
            core: Mutex::new(core),
            sample_rate,
            voice_capacity: voices,
            clock: AtomicI64::new(0),
            active: AtomicUsize::new(0),
            rendered: AtomicU64::new(0),
        }
    }

    /// Queues a command; false when the queue is full.
    pub fn submit(&self, command: Command) -> bool {
        self.commands.push(command).is_ok()
    }

    /// Removes the oldest event, if any.
    pub fn take_event(&self) -> Option<Event> {
        self.events.pop()
    }

    /// The output sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Frames rendered so far.
    pub fn clock(&self) -> i64 {
        self.clock.load(Ordering::Relaxed)
    }

    /// How many voices there are.
    pub fn voice_capacity(&self) -> usize {
        self.voice_capacity
    }

    /// How many voices were audible in the last block.
    pub fn active_voices(&self) -> usize {
        self.active.load(Ordering::Relaxed)
    }

    /// Frames rendered so far.
    pub fn rendered_frames(&self) -> u64 {
        self.rendered.load(Ordering::Relaxed)
    }

    /// Renders interleaved stereo into `output` and returns the frames written.
    pub fn render(&self, output: &mut [f32]) -> usize {
        let mut core = self.core.lock().unwrap_or_else(PoisonError::into_inner);
        self.drain_commands(&mut core);
        let total = output.len() / CHANNELS;
        let mut done = 0;
        for block in output.chunks_mut(BLOCK_FRAMES * CHANNELS) {
            let frames = block.len() / CHANNELS;
            if frames == 0 {
                break;
            }
            self.render_block(&mut core, block);
            done += frames;
        }
        done.min(total)
    }

    /// Renders and discards `frames` frames, advancing the clock.
    pub fn advance(&self, frames: usize) {
        let mut core = self.core.lock().unwrap_or_else(PoisonError::into_inner);
        self.drain_commands(&mut core);
        let mut discard = [0.0_f32; BLOCK_FRAMES * CHANNELS];
        let mut done = 0;
        while done < frames {
            let count = BLOCK_FRAMES.min(frames - done);
            let block = &mut discard[..count * CHANNELS];
            self.render_block(&mut core, block);
            done += count;
        }
    }

    /// Applies every queued command.
    fn drain_commands(&self, core: &mut Core) {
        while let Some(command) = self.commands.pop() {
            self.apply(core, command);
        }
    }

    /// Ends a voice and reports it.
    fn release(&self, core: &mut Core, index: usize, kind: EventKind) {
        let Some(voice) = core.voices.get_mut(index) else {
            return;
        };
        if !voice.active {
            return;
        }
        let event = Event {
            kind,
            voice: index as u32,
            generation: voice.generation,
            source: std::mem::take(&mut voice.source),
            position: voice.position as i64,
        };
        let _ = self.events.push(event);
        voice.active = false;
        voice.paused = false;
        voice.started = false;
        voice.position = 0.0;
    }

    /// Applies one command.
    fn apply(&self, core: &mut Core, command: Command) {
        match command {
            Command::Master(gain) => core.master_gain = gain,
            Command::Suspend(flag) => core.suspended = flag,
            Command::Reverb(settings) => {
                core.reverb_settings = settings;
                core.reverb.configure(&settings);
            }
            Command::Bus { bus, settings } => {
                if let Some(slot) = core.buses.get_mut(bus as usize) {
                    *slot = settings;
                }
            }
            Command::StopAll => {
                for index in 0..core.voices.len() {
                    self.release(core, index, EventKind::Finished);
                }
            }
            Command::Start(start) => self.start(core, start),
            Command::Update {
                voice,
                generation,
                bus,
                looping,
                parameters,
            } => {
                if let Some(target) = Self::live(core, voice, generation) {
                    target.target = parameters;
                    target.bus = bus;
                    target.looping = looping;
                }
            }
            Command::Pause { voice, generation } => {
                if let Some(target) = Self::live(core, voice, generation) {
                    target.paused = true;
                }
            }
            Command::Resume { voice, generation } => {
                if let Some(target) = Self::live(core, voice, generation) {
                    target.paused = false;
                }
            }
            Command::Stop { voice, generation } => {
                if Self::live(core, voice, generation).is_some() {
                    self.release(core, voice as usize, EventKind::Released);
                }
            }
        }
    }

    /// The voice, if it is active and in the given generation.
    fn live(core: &mut Core, voice: u32, generation: u32) -> Option<&mut Voice> {
        core.voices
            .get_mut(voice as usize)
            .filter(|found| found.active && found.generation == generation)
    }

    /// Starts a voice.
    fn start(&self, core: &mut Core, start: Start) {
        let index = start.voice as usize;
        if index >= core.voices.len() {
            return;
        }
        if core.voices.get(index).is_some_and(|voice| voice.active) {
            self.release(core, index, EventKind::Released);
        }
        let sample_rate = core.sample_rate;
        let Some(voice) = core.voices.get_mut(index) else {
            return;
        };
        voice.active = true;
        voice.paused = false;
        voice.started = false;
        voice.generation = start.generation;
        voice.bus = start.bus;
        voice.source = start.source;
        voice.looping = start.looping;
        voice.position = start.offset as f64;
        voice.rate_scale = if start.source_rate == 0 {
            1.0
        } else {
            f64::from(start.source_rate) / f64::from(sample_rate)
        };
        voice.stream_fraction = 2.0;
        voice.stream_a_left = 0.0;
        voice.stream_a_right = 0.0;
        voice.stream_b_left = 0.0;
        voice.stream_b_right = 0.0;
        voice.start_frame = start.start_frame;
        voice.target = start.parameters;
        voice.current = start.parameters;
        voice.current.gain_left = 0.0;
        voice.current.gain_right = 0.0;
        voice.low_pass_left = 0.0;
        voice.low_pass_right = 0.0;
    }

    /// Renders one block of at most [`BLOCK_FRAMES`] frames.
    fn render_block(&self, core: &mut Core, block: &mut [f32]) {
        let frames = block.len() / CHANNELS;
        block.fill(0.0);
        let bus_count = core.buses.len();
        let clock = self.clock.load(Ordering::Relaxed);
        core.bus_scratch[..bus_count * CHANNELS * frames].fill(0.0);
        core.reverb_scratch[..frames].fill(0.0);
        let mut audible = 0_usize;

        for index in 0..core.voices.len() {
            if self.render_voice(core, index, frames, clock) {
                audible += 1;
            }
        }

        for bus in 0..bus_count {
            let settings = core.buses[bus];
            let gain = if settings.muted {
                0.0
            } else {
                crate::max_of(settings.gain, 0.0)
            };
            let cutoff = clamp(settings.low_pass, 0.02, 1.0);
            let mut state_left = core.bus_low_pass[bus * 2];
            let mut state_right = core.bus_low_pass[(bus * 2) + 1];
            for frame in 0..frames {
                let offset = ((bus * frames) + frame) * CHANNELS;
                state_left += (core.bus_scratch[offset] - state_left) * cutoff;
                state_right += (core.bus_scratch[offset + 1] - state_right) * cutoff;
                block[frame * CHANNELS] += state_left * gain;
                block[(frame * CHANNELS) + 1] += state_right * gain;
            }
            core.bus_low_pass[bus * 2] = state_left;
            core.bus_low_pass[(bus * 2) + 1] = state_right;
        }

        for frame in 0..frames {
            core.master_current = approach(core.master_current, core.master_gain, core.ramp);
            let input = core.reverb_scratch[frame] * core.reverb_settings.send;
            let wet = core.reverb.process(input);
            let offset = frame * CHANNELS;
            block[offset] = (block[offset] + wet.left) * core.master_current;
            block[offset + 1] = (block[offset + 1] + wet.right) * core.master_current;
        }

        self.clock.store(clock + frames as i64, Ordering::Relaxed);
        self.active.store(audible, Ordering::Relaxed);
        self.rendered.fetch_add(frames as u64, Ordering::Relaxed);
    }

    /// Mixes one voice into the block. Returns whether it stays audible.
    fn render_voice(&self, core: &mut Core, index: usize, frames: usize, clock: i64) -> bool {
        let bus_count = core.buses.len();
        let sample_rate = core.sample_rate;
        let ramp = core.ramp;
        let suspended = core.suspended;
        let Core {
            voices,
            buses,
            bus_scratch,
            reverb_scratch,
            ..
        } = core;
        let Some(voice) = voices.get_mut(index) else {
            return false;
        };
        if !voice.active || (voice.source.clip.is_none() && voice.source.ring.is_none()) {
            return false;
        }
        let clip = voice.source.clip.clone();
        let ring = voice.source.ring.clone();
        let bus = if (voice.bus as usize) < bus_count {
            voice.bus as usize
        } else {
            bus_count - 1
        };
        let settings = buses[bus];
        let rate = f64::from(crate::max_of(voice.target.rate, 0.001))
            * match &clip {
                Some(clip) => f64::from(clip.sample_rate()) / f64::from(sample_rate),
                None => voice.rate_scale,
            };
        let stereo_source = !voice.target.spatial
            && match (&clip, &ring) {
                (Some(clip), _) => clip.channels() > 1,
                (None, Some(ring)) => ring.channels() > 1,
                (None, None) => false,
            };
        let mut finished = false;
        for frame in 0..frames {
            if finished {
                break;
            }
            let now = clock + frame as i64;
            if !voice.started {
                if now < voice.start_frame {
                    continue;
                }
                voice.started = true;
            }
            if voice.paused || suspended {
                continue;
            }
            if let Some(clip) = &clip
                && voice.position >= clip.frames() as f64
            {
                if !voice.looping || clip.frames() <= 0 {
                    finished = true;
                    break;
                }
                voice.position %= clip.frames() as f64;
            }
            voice.current.gain_left =
                approach(voice.current.gain_left, voice.target.gain_left, ramp);
            voice.current.gain_right =
                approach(voice.current.gain_right, voice.target.gain_right, ramp);
            voice.current.low_pass = approach(voice.current.low_pass, voice.target.low_pass, ramp);
            voice.current.reverb_send =
                approach(voice.current.reverb_send, voice.target.reverb_send, ramp);

            let (mut left, mut right);
            match (&clip, &ring) {
                (None, Some(ring)) => {
                    while voice.stream_fraction >= 1.0 {
                        voice.stream_fraction -= 1.0;
                        voice.stream_a_left = voice.stream_b_left;
                        voice.stream_a_right = voice.stream_b_right;
                        let next = match ring.read_frame() {
                            Some(next) => next,
                            None => {
                                if ring.exhausted() {
                                    finished = true;
                                    break;
                                }
                                ring.count_underrun();
                                StereoFrame::default()
                            }
                        };
                        voice.stream_b_left = next.left;
                        voice.stream_b_right = next.right;
                        voice.position += 1.0;
                    }
                    if finished {
                        break;
                    }
                    let blend = voice.stream_fraction as f32;
                    left =
                        voice.stream_a_left + ((voice.stream_b_left - voice.stream_a_left) * blend);
                    right = voice.stream_a_right
                        + ((voice.stream_b_right - voice.stream_a_right) * blend);
                    if !stereo_source {
                        let mono = (left + right) * 0.5;
                        left = mono;
                        right = mono;
                    }
                }
                (Some(clip), _) if stereo_source => {
                    left = clip_frame_channel(clip, voice.position, 0);
                    right = clip_frame_channel(clip, voice.position, 1);
                }
                (Some(clip), _) => {
                    let mono = clip_frame_mono(clip, voice.position);
                    left = mono;
                    right = mono;
                }
                (None, None) => return false,
            }
            let cutoff = clamp(voice.current.low_pass, 0.02, 1.0);
            voice.low_pass_left += (left - voice.low_pass_left) * cutoff;
            voice.low_pass_right += (right - voice.low_pass_right) * cutoff;
            left = voice.low_pass_left * voice.current.gain_left;
            right = voice.low_pass_right * voice.current.gain_right;

            let offset = ((bus * frames) + frame) * CHANNELS;
            bus_scratch[offset] += left;
            bus_scratch[offset + 1] += right;
            if let Some(input) = reverb_scratch.get_mut(frame) {
                *input += (left + right)
                    * 0.5
                    * clamp(voice.current.reverb_send + settings.reverb_send, 0.0, 1.0);
            }
            if clip.is_none() {
                voice.stream_fraction += rate;
            } else {
                voice.position += rate;
            }
        }
        if finished {
            self.release(core, index, EventKind::Finished);
            return false;
        }
        true
    }
}

/// A mixer handle the control thread and the device thread both hold.
pub type SharedMixer = Arc<Mixer>;
