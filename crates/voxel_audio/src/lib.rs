//! The stateless mathematics of the engine's audio: spatialisation, zones and
//! unit conversions. State, voices and devices stay with the engine.

mod authored;
mod clip;
mod error;
mod handle;
mod mix;
mod mixer;
mod queue;
mod reverb;
mod selector;
mod span;
mod spatial;
mod stream;
mod units;
mod wav;
mod world;
mod zone;

pub use spatial::{
    Attenuation, Cone, Rolloff, SpatialInput, SpatialResult, cone_attenuation,
    distance_attenuation, doppler_rate, spatialize,
};
pub use units::{
    bus_id, decibels_to_gain, frames_from_seconds, gain_to_decibels, seconds_from_frames,
};
pub use zone::{Environment, ZoneVolume, blend};

pub use authored::{
    AudioBus, AudioListener, AudioSource, AudioWorld, AudioZone, SourceSettings, ZoneSettings,
    bus_names,
};
pub use clip::{
    Clip, ClipInfo, DEFAULT_SAMPLE_RATE, Format, StreamPolicy, Tone, resolved_stream_policy, tone,
};
pub use error::Error;
pub use handle::{Handle, SlotMap};
pub use mixer::{
    BusSettings, CHANNELS, Command, DEFAULT_VOICE_BUDGET, Event, EventKind, Mixer, MixerConfig,
    SharedMixer, Start, VoiceParameters, VoiceSource,
};
pub use queue::Queue;
pub use reverb::{Reverb, ReverbSettings};
pub use span::FileSpan;
pub use stream::{StereoFrame, Stream, StreamRing};
pub use wav::{WavStream, decode as decode_wav, probe as probe_wav};

/// `std::max` for floats: the first value unless the second is larger.
pub(crate) fn max_of(a: f32, b: f32) -> f32 {
    voxel_math::max(a, b)
}
pub use mix::{Mix, MixBus, blend as blend_mix};
pub use selector::{EntryShape, Range, ResourceShape, Selection, SelectionMode, Selector};
pub use world::{
    BUS_CAPACITY, Backend, BusInput, ListenerInput, ListenerOutput, ObstructionQuery,
    ObstructionSettings, OneShot, PlaybackState, PlaybackStatus, SourceInput, SourceOutput,
    SourcePlay, Stats, StreamOpener, UpdateInput, UpdateOutput, WavOpener, World, WorldConfig,
    ZoneInput, cannot_stream, unsupported,
};
