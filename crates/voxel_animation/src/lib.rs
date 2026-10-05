//! Animation of the engine: clips of keyed tracks, their sampling, and the
//! players that blend, section, chain and capture them while firing events.
//! Everything evaluates in the order of the C++ engine it replaced, so results
//! match bit for bit.

mod advance;
mod blend;
mod clip;
mod easing;
mod player;
mod sample;
mod world;

pub use clip::{Clip, Interpolation, Key, LoopMode, Marker, Track, TrackKind};
pub use easing::{Ease, Easing, Transition, ease_curve};
pub use player::{
    ClipEntry, PlayOptions, Playback, Player, RootMotion, Section, Status, StatusChange,
};
pub use sample::{
    Range, Sample, Trigger, keys_in_range, sample_flag, sample_rotation, sample_vector,
};
pub use voxel_slot::Handle;
pub use world::{Output, World};
