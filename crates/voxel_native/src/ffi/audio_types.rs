//! The `repr(C)` structs of the audio world calls, and their conversions to and
//! from the Rust types. Every struct mirrors one in
//! `engine/audio/audio_bridge.hpp`.

use voxel_audio::{
    Attenuation, BusInput, BusSettings, ClipInfo, Cone, Environment, Format, Handle, ListenerInput,
    MixBus, ObstructionQuery, ObstructionSettings, OneShot, PlaybackState, PlaybackStatus, Rolloff,
    SourceInput, SourcePlay, Stats, StreamPolicy, WorldConfig, ZoneInput, ZoneVolume,
};
use voxel_math::{Basis, Transform, Vec3};

/// A vector as three floats.
pub type Vector = [f32; 3];

/// A generational handle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HandleC {
    /// The slot.
    pub index: u32,
    /// The generation.
    pub generation: u32,
}

impl From<HandleC> for Handle {
    /// Reads a handle from its C layout.
    fn from(value: HandleC) -> Self {
        Self {
            index: value.index,
            generation: value.generation,
        }
    }
}

impl From<Handle> for HandleC {
    /// Writes a handle to its C layout.
    fn from(value: Handle) -> Self {
        Self {
            index: value.index,
            generation: value.generation,
        }
    }
}

/// A pose: basis columns then origin.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TransformC {
    /// The basis columns x, y and z.
    pub basis: [Vector; 3],
    /// The origin.
    pub origin: Vector,
}

impl From<TransformC> for Transform {
    /// Reads a transform from its C layout.
    fn from(value: TransformC) -> Self {
        let [x, y, z] = value.basis.map(Vec3::from_array);
        Self {
            basis: Basis::new(x, y, z),
            origin: Vec3::from_array(value.origin),
        }
    }
}

/// The shape of a clip.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClipInfoC {
    /// 0 unknown, 1 wav, 2 flac, 3 mp3.
    pub format: u32,
    /// Frames per second.
    pub sample_rate: u32,
    /// Samples per frame.
    pub channels: u32,
    /// Padding that keeps `frames` aligned.
    pub reserved: u32,
    /// Length in frames.
    pub frames: i64,
    /// 0 automatic, 1 decompressed, 2 stream.
    pub policy: u32,
}

/// The format of a code; anything unknown is unknown.
pub fn format_of(code: u32) -> Format {
    match code {
        1 => Format::Wav,
        2 => Format::Flac,
        3 => Format::Mp3,
        _ => Format::Unknown,
    }
}

/// The code of a format.
fn format_code(format: Format) -> u32 {
    match format {
        Format::Unknown => 0,
        Format::Wav => 1,
        Format::Flac => 2,
        Format::Mp3 => 3,
    }
}

/// The policy of a code; anything unknown is automatic.
pub fn policy_of(code: u32) -> StreamPolicy {
    match code {
        1 => StreamPolicy::Decompressed,
        2 => StreamPolicy::Stream,
        _ => StreamPolicy::Automatic,
    }
}

/// The code of a policy.
pub fn policy_code(policy: StreamPolicy) -> u32 {
    match policy {
        StreamPolicy::Automatic => 0,
        StreamPolicy::Decompressed => 1,
        StreamPolicy::Stream => 2,
    }
}

impl From<ClipInfoC> for ClipInfo {
    /// Reads a clip shape from its C layout.
    fn from(value: ClipInfoC) -> Self {
        Self {
            format: format_of(value.format),
            sample_rate: value.sample_rate,
            channels: value.channels,
            frames: value.frames,
            policy: policy_of(value.policy),
        }
    }
}

impl From<ClipInfo> for ClipInfoC {
    /// Writes a clip shape to its C layout.
    fn from(value: ClipInfo) -> Self {
        Self {
            format: format_code(value.format),
            sample_rate: value.sample_rate,
            channels: value.channels,
            reserved: 0,
            frames: value.frames,
            policy: policy_code(value.policy),
        }
    }
}

/// How a world is sized; also the normalised result.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WorldConfigC {
    /// 0 null, 1 offline, 2 device.
    pub backend: u32,
    /// Output sample rate.
    pub sample_rate: u32,
    /// Voices that can sound at once.
    pub voice_budget: u32,
    /// Mixer queue capacity.
    pub command_capacity: u32,
    /// Streamed playbacks that can sound at once.
    pub stream_voices: u32,
    /// Frames per stream ring.
    pub stream_buffer_frames: u32,
    /// Seconds for gain changes to settle.
    pub ramp_seconds: f32,
}

impl From<WorldConfigC> for WorldConfig {
    /// Reads a world configuration from its C layout.
    fn from(value: WorldConfigC) -> Self {
        Self {
            backend: match value.backend {
                1 => voxel_audio::Backend::Offline,
                2 => voxel_audio::Backend::Device,
                _ => voxel_audio::Backend::Null,
            },
            sample_rate: value.sample_rate,
            voice_budget: value.voice_budget,
            command_capacity: value.command_capacity,
            stream_voices: value.stream_voices,
            stream_buffer_frames: value.stream_buffer_frames,
            ramp_seconds: value.ramp_seconds,
        }
    }
}

impl From<&WorldConfig> for WorldConfigC {
    /// Writes a world configuration to its C layout.
    fn from(value: &WorldConfig) -> Self {
        Self {
            backend: match value.backend {
                voxel_audio::Backend::Null => 0,
                voxel_audio::Backend::Offline => 1,
                voxel_audio::Backend::Device => 2,
            },
            sample_rate: value.sample_rate,
            voice_budget: value.voice_budget,
            command_capacity: value.command_capacity,
            stream_voices: value.stream_voices,
            stream_buffer_frames: value.stream_buffer_frames,
            ramp_seconds: value.ramp_seconds,
        }
    }
}

/// A distance model and cone.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShapingC {
    /// 0 inverse distance, 1 linear, 2 none.
    pub rolloff: u32,
    /// Distance inside which gain is one.
    pub minimum_distance: f32,
    /// Distance at which the rolloff ends.
    pub maximum_distance: f32,
    /// Cone inner angle in degrees.
    pub cone_inner_degrees: f32,
    /// Cone outer angle in degrees.
    pub cone_outer_degrees: f32,
    /// Gain outside the cone.
    pub cone_outer_gain: f32,
}

impl ShapingC {
    /// The attenuation of the shaping.
    pub fn attenuation(&self) -> Attenuation {
        Attenuation {
            rolloff: match self.rolloff {
                1 => Rolloff::Linear,
                2 => Rolloff::None,
                _ => Rolloff::InverseDistance,
            },
            minimum_distance: self.minimum_distance,
            maximum_distance: self.maximum_distance,
        }
    }

    /// The cone of the shaping.
    pub fn cone(&self) -> Cone {
        Cone {
            inner_degrees: self.cone_inner_degrees,
            outer_degrees: self.cone_outer_degrees,
            outer_gain: self.cone_outer_gain,
        }
    }
}

/// A source snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SourceInputC {
    /// The handle.
    pub handle: HandleC,
    /// Distance model and cone.
    pub shaping: ShapingC,
    /// The pose.
    pub transform: TransformC,
    /// Position at the previous update.
    pub previous_origin: Vector,
    /// Velocity as last derived or supplied.
    pub velocity: Vector,
    /// Bus identifier, or zero.
    pub bus: u32,
    /// Priority.
    pub priority: i32,
    /// Doppler exaggeration.
    pub doppler_scale: f32,
    /// Measured obstruction.
    pub obstruction: f32,
    /// Smoothed obstruction.
    pub smoothed_obstruction: f32,
    /// Bit 0 enabled, 1 looping, 2 spatial, 3 doppler, 4 occlusion, 5
    /// velocity supplied, 6 has previous.
    pub flags: u32,
}

impl From<&SourceInputC> for SourceInput {
    /// Reads a source snapshot from its C layout.
    fn from(value: &SourceInputC) -> Self {
        let flag = |bit: u32| value.flags & (1 << bit) != 0;
        Self {
            handle: value.handle.into(),
            enabled: flag(0),
            looping: flag(1),
            spatial: flag(2),
            doppler: flag(3),
            occlusion_enabled: flag(4),
            bus: value.bus,
            priority: value.priority,
            attenuation: value.shaping.attenuation(),
            cone: value.shaping.cone(),
            doppler_scale: value.doppler_scale,
            transform: value.transform.into(),
            previous_origin: Vec3::from_array(value.previous_origin),
            velocity: Vec3::from_array(value.velocity),
            velocity_supplied: flag(5),
            has_previous: flag(6),
            obstruction: value.obstruction,
            smoothed_obstruction: value.smoothed_obstruction,
        }
    }
}

/// What the update derived for a source.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SourceOutputC {
    /// The velocity to keep.
    pub velocity: Vector,
    /// The smoothed obstruction to keep.
    pub smoothed_obstruction: f32,
}

/// A listener snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ListenerInputC {
    /// The handle.
    pub handle: HandleC,
    /// The pose.
    pub transform: TransformC,
    /// Position at the previous update.
    pub previous_origin: Vector,
    /// Velocity as last derived or supplied.
    pub velocity: Vector,
    /// Gain.
    pub gain: f32,
    /// Bit 0 enabled, 1 velocity supplied, 2 has previous.
    pub flags: u32,
}

impl From<&ListenerInputC> for ListenerInput {
    /// Reads a listener snapshot from its C layout.
    fn from(value: &ListenerInputC) -> Self {
        let flag = |bit: u32| value.flags & (1 << bit) != 0;
        Self {
            handle: value.handle.into(),
            enabled: flag(0),
            gain: value.gain,
            transform: value.transform.into(),
            previous_origin: Vec3::from_array(value.previous_origin),
            velocity: Vec3::from_array(value.velocity),
            velocity_supplied: flag(1),
            has_previous: flag(2),
        }
    }
}

/// What the update derived for a listener.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ListenerOutputC {
    /// The velocity to keep.
    pub velocity: Vector,
}

/// An environment.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EnvironmentC {
    /// Reverb send.
    pub reverb_send: f32,
    /// Reverb decay in seconds.
    pub reverb_decay_seconds: f32,
    /// Reverb damping.
    pub reverb_damping: f32,
    /// High-frequency damping.
    pub high_frequency_damping: f32,
    /// Ambient gain.
    pub ambient_gain: f32,
}

impl From<&EnvironmentC> for Environment {
    /// Reads an environment from its C layout.
    fn from(value: &EnvironmentC) -> Self {
        Self {
            reverb_send: value.reverb_send,
            reverb_decay_seconds: value.reverb_decay_seconds,
            reverb_damping: value.reverb_damping,
            high_frequency_damping: value.high_frequency_damping,
            ambient_gain: value.ambient_gain,
        }
    }
}

impl From<Environment> for EnvironmentC {
    /// Writes an environment to its C layout.
    fn from(value: Environment) -> Self {
        Self {
            reverb_send: value.reverb_send,
            reverb_decay_seconds: value.reverb_decay_seconds,
            reverb_damping: value.reverb_damping,
            high_frequency_damping: value.high_frequency_damping,
            ambient_gain: value.ambient_gain,
        }
    }
}

/// A zone snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ZoneInputC {
    /// The handle.
    pub handle: HandleC,
    /// The pose.
    pub transform: TransformC,
    /// Half size of the box.
    pub half_extents: Vector,
    /// The environment inside.
    pub environment: EnvironmentC,
    /// Width of the soft edge.
    pub transition_distance: f32,
    /// Seconds a transition takes.
    pub transition_seconds: f32,
    /// Priority.
    pub priority: i32,
    /// Bit 0 enabled, 1 exclusive.
    pub flags: u32,
}

impl From<&ZoneInputC> for ZoneInput {
    /// Reads a zone snapshot from its C layout.
    fn from(value: &ZoneInputC) -> Self {
        Self {
            handle: value.handle.into(),
            volume: ZoneVolume {
                enabled: value.flags & 1 != 0,
                transform: value.transform.into(),
                half_extents: Vec3::from_array(value.half_extents),
                transition_distance: value.transition_distance,
            },
            priority: value.priority,
            exclusive: value.flags & 2 != 0,
            environment: (&value.environment).into(),
            transition_seconds: value.transition_seconds,
        }
    }
}

/// A bus snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BusInputC {
    /// The identifier.
    pub id: u32,
    /// Gain.
    pub gain: f32,
    /// Low-pass cutoff.
    pub low_pass: f32,
    /// Reverb send.
    pub reverb_send: f32,
    /// Nonzero when muted.
    pub muted: u32,
}

impl From<&BusInputC> for BusInput {
    /// Reads a bus snapshot from its C layout.
    fn from(value: &BusInputC) -> Self {
        Self {
            id: value.id,
            settings: BusSettings {
                gain: value.gain,
                muted: value.muted != 0,
                low_pass: value.low_pass,
                reverb_send: value.reverb_send,
            },
        }
    }
}

/// Obstruction settings.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ObstructionSettingsC {
    /// Nonzero when evaluated.
    pub enabled: u32,
    /// Sources tested per update.
    pub queries_per_frame: u32,
    /// Farthest tested source.
    pub maximum_distance: f32,
    /// Seconds to build up.
    pub attack_seconds: f32,
    /// Seconds to clear.
    pub release_seconds: f32,
    /// Gain of a fully obstructed direct path.
    pub direct_gain: f32,
    /// Cutoff of a fully obstructed direct path.
    pub low_pass: f32,
}

impl From<&ObstructionSettingsC> for ObstructionSettings {
    /// Reads obstruction settings from their C layout.
    fn from(value: &ObstructionSettingsC) -> Self {
        Self {
            enabled: value.enabled != 0,
            queries_per_frame: value.queries_per_frame,
            maximum_distance: value.maximum_distance,
            attack_seconds: value.attack_seconds,
            release_seconds: value.release_seconds,
            direct_gain: value.direct_gain,
            low_pass: value.low_pass,
        }
    }
}

/// An obstruction query.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueryC {
    /// The source.
    pub source: HandleC,
    /// Listener position.
    pub listener: Vector,
    /// Source position.
    pub position: Vector,
}

impl From<&ObstructionQuery> for QueryC {
    /// Writes a query to its C layout.
    fn from(value: &ObstructionQuery) -> Self {
        Self {
            source: value.source.into(),
            listener: value.listener.to_array(),
            position: value.position.to_array(),
        }
    }
}

/// Counters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatsC {
    /// Sources.
    pub sources: u64,
    /// Playbacks.
    pub voices: u64,
    /// Audible playbacks.
    pub audible_voices: u64,
    /// Playbacks without a voice.
    pub virtual_voices: u64,
    /// Stolen voices.
    pub stolen_voices: u64,
    /// Dropped commands.
    pub dropped_commands: u64,
    /// Queries scheduled.
    pub obstruction_queries: u64,
    /// Frames rendered.
    pub rendered_frames: u64,
}

impl From<Stats> for StatsC {
    /// Writes counters to their C layout.
    fn from(value: Stats) -> Self {
        Self {
            sources: value.sources as u64,
            voices: value.voices as u64,
            audible_voices: value.audible_voices as u64,
            virtual_voices: value.virtual_voices as u64,
            stolen_voices: value.stolen_voices as u64,
            dropped_commands: value.dropped_commands as u64,
            obstruction_queries: value.obstruction_queries as u64,
            rendered_frames: value.rendered_frames,
        }
    }
}

/// What a source hands a new playback.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SourcePlayC {
    /// The source.
    pub source: HandleC,
    /// The resource.
    pub resource: HandleC,
    /// Distance model and cone.
    pub shaping: ShapingC,
    /// The pose.
    pub transform: TransformC,
    /// Bus identifier, or zero.
    pub bus: u32,
    /// Priority.
    pub priority: i32,
    /// Doppler exaggeration.
    pub doppler_scale: f32,
    /// Gain.
    pub gain: f32,
    /// Pitch.
    pub pitch: f32,
    /// Reverb send.
    pub reverb_send: f32,
    /// Bit 0 looping, 1 spatial, 2 doppler.
    pub flags: u32,
}

impl From<&SourcePlayC> for SourcePlay {
    /// Reads playback properties from their C layout.
    fn from(value: &SourcePlayC) -> Self {
        Self {
            source: value.source.into(),
            resource: value.resource.into(),
            bus: value.bus,
            looping: value.flags & 1 != 0,
            spatial: value.flags & 2 != 0,
            doppler: value.flags & 4 != 0,
            doppler_scale: value.doppler_scale,
            gain: value.gain,
            pitch: value.pitch,
            priority: value.priority,
            reverb_send: value.reverb_send,
            attenuation: value.shaping.attenuation(),
            cone: value.shaping.cone(),
            transform: value.transform.into(),
        }
    }
}

/// A fire-and-forget sound.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OneShotC {
    /// The resource.
    pub resource: HandleC,
    /// Position.
    pub position: Vector,
    /// Velocity.
    pub velocity: Vector,
    /// Distance model.
    pub shaping: ShapingC,
    /// Bus identifier, or zero.
    pub bus: u32,
    /// Priority.
    pub priority: i32,
    /// Gain.
    pub gain: f32,
    /// Pitch.
    pub pitch: f32,
    /// Reverb send.
    pub reverb_send: f32,
    /// Nonzero when spatial.
    pub spatial: u32,
}

impl From<&OneShotC> for OneShot {
    /// Reads a one-shot from its C layout.
    fn from(value: &OneShotC) -> Self {
        Self {
            resource: value.resource.into(),
            position: Vec3::from_array(value.position),
            velocity: Vec3::from_array(value.velocity),
            spatial: value.spatial != 0,
            bus: value.bus,
            gain: value.gain,
            pitch: value.pitch,
            priority: value.priority,
            reverb_send: value.reverb_send,
            attenuation: value.shaping.attenuation(),
        }
    }
}

/// A playback's status.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatusC {
    /// 0 invalid, 1 playing, 2 paused, 3 finished.
    pub state: u32,
    /// Nonzero when it has no voice.
    pub virtualized: u32,
    /// Position in source frames.
    pub position: i64,
}

impl From<PlaybackStatus> for StatusC {
    /// Writes a status to its C layout.
    fn from(value: PlaybackStatus) -> Self {
        Self {
            state: match value.state {
                PlaybackState::Invalid => 0,
                PlaybackState::Playing => 1,
                PlaybackState::Paused => 2,
                PlaybackState::Finished => 3,
            },
            virtualized: u32::from(value.virtualized),
            position: value.position,
        }
    }
}

/// One bus overlay of a mix.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MixBusC {
    /// The bus identifier.
    pub bus: u32,
    /// Gain.
    pub gain: f32,
    /// Low-pass cutoff.
    pub low_pass: f32,
    /// Reverb send.
    pub reverb_send: f32,
}

impl From<&MixBusC> for MixBus {
    /// Reads an overlay from its C layout.
    fn from(value: &MixBusC) -> Self {
        Self {
            bus: value.bus,
            gain: value.gain,
            low_pass: value.low_pass,
            reverb_send: value.reverb_send,
        }
    }
}

impl From<&MixBus> for MixBusC {
    /// Writes an overlay to its C layout.
    fn from(value: &MixBus) -> Self {
        Self {
            bus: value.bus,
            gain: value.gain,
            low_pass: value.low_pass,
            reverb_send: value.reverb_send,
        }
    }
}

/// The sizes of the C structs, asserted against `sizeof` in
/// `engine/audio/audio_bridge.hpp` so the two layouts cannot drift apart.
const _: () = {
    assert!(size_of::<HandleC>() == 8);
    assert!(size_of::<TransformC>() == 48);
    assert!(size_of::<ClipInfoC>() == 32);
    assert!(size_of::<WorldConfigC>() == 28);
    assert!(size_of::<ShapingC>() == 24);
    assert!(size_of::<SourceInputC>() == 128);
    assert!(size_of::<SourceOutputC>() == 16);
    assert!(size_of::<ListenerInputC>() == 88);
    assert!(size_of::<ListenerOutputC>() == 12);
    assert!(size_of::<EnvironmentC>() == 20);
    assert!(size_of::<ZoneInputC>() == 104);
    assert!(size_of::<BusInputC>() == 20);
    assert!(size_of::<ObstructionSettingsC>() == 28);
    assert!(size_of::<QueryC>() == 32);
    assert!(size_of::<StatsC>() == 64);
    assert!(size_of::<SourcePlayC>() == 116);
    assert!(size_of::<OneShotC>() == 80);
    assert!(size_of::<StatusC>() == 16);
    assert!(size_of::<MixBusC>() == 16);
};
