//! The authored data of a clip: tracks of keys and the markers that name times.

use voxel_math::{Quat, Vec3};

use crate::easing::Easing;

/// The property a track drives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackKind {
    /// The local translation.
    #[default]
    Position,
    /// The local rotation.
    Rotation,
    /// The local scale.
    Scale,
    /// Whether the entity is active.
    Active,
    /// A named event; never interpolated.
    Event,
}

impl TrackKind {
    /// Decodes the integer the C++ side stores; unknown values are position.
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Rotation,
            2 => Self::Scale,
            3 => Self::Active,
            4 => Self::Event,
            _ => Self::Position,
        }
    }

    /// The integer the C++ side stores.
    pub fn code(self) -> u32 {
        match self {
            Self::Position => 0,
            Self::Rotation => 1,
            Self::Scale => 2,
            Self::Active => 3,
            Self::Event => 4,
        }
    }

    /// The value a vector track holds when it has no keys.
    pub fn rest_vector(self) -> Vec3 {
        if self == Self::Scale {
            Vec3::new(1.0, 1.0, 1.0)
        } else {
            Vec3::default()
        }
    }
}

/// How values are interpolated between keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// The earlier key's value.
    Nearest,
    /// A straight line or great arc.
    #[default]
    Linear,
    /// A Catmull-Rom spline through the neighbouring keys.
    Cubic,
}

impl Interpolation {
    /// Decodes the integer the C++ side stores; unknown values are linear.
    pub fn from_code(code: u32) -> Self {
        match code {
            0 => Self::Nearest,
            2 => Self::Cubic,
            _ => Self::Linear,
        }
    }
}

/// How a clip repeats when playback passes its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    /// Stops on the last frame.
    #[default]
    None,
    /// Wraps to the start.
    Linear,
    /// Reverses at each end.
    PingPong,
}

impl LoopMode {
    /// Decodes the integer the C++ side stores; unknown values do not loop.
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Linear,
            2 => Self::PingPong,
            _ => Self::None,
        }
    }
}

/// One keyframe of a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// The time in seconds.
    pub time: f32,
    /// The value of a position or scale key.
    pub vector: Vec3,
    /// The value of a rotation key.
    pub rotation: Quat,
    /// The value of an active key.
    pub flag: bool,
    /// The name an event key fires.
    pub event: String,
    /// The easing of the segment that leaves the key.
    pub easing: Easing,
}

impl Default for Key {
    /// A key at time zero holding the rest values.
    fn default() -> Self {
        Self {
            time: 0.0,
            vector: Vec3::default(),
            rotation: Quat::IDENTITY,
            flag: true,
            event: String::new(),
            easing: Easing::default(),
        }
    }
}

/// A timeline of keys sorted by time, driving one property of one target.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The property driven.
    pub kind: TrackKind,
    /// How values between keys are found.
    pub interpolation: Interpolation,
    /// The entity path the track addresses; empty for the player's own entity.
    pub target: String,
    /// Whether the track is played.
    pub enabled: bool,
    /// The keys, sorted by time.
    pub keys: Vec<Key>,
}

/// A named time of a clip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marker {
    /// The marker name.
    pub name: String,
    /// The time in seconds.
    pub time: f32,
}

/// An authored clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The length in seconds.
    pub duration: f32,
    /// What happens at the end.
    pub loop_mode: LoopMode,
    /// The tracks.
    pub tracks: Vec<Track>,
    /// The markers, sorted by time.
    pub markers: Vec<Marker>,
}

impl Clip {
    /// Finds the first marker with a name.
    pub fn marker(&self, name: &str) -> Option<&Marker> {
        self.markers.iter().find(|marker| marker.name == name)
    }
}
