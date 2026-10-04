//! The `repr(C)` structs of the animation calls and their conversions to and
//! from the Rust types. Every struct mirrors one in
//! `engine/scene/animation_bridge.hpp`.

use voxel_animation::{
    Clip, Ease, Easing, Interpolation, Key, LoopMode, Marker, PlayOptions, Range, Track, TrackKind,
    Transition,
};
use voxel_math::{Quat, Vec3};

/// A generational handle.
pub use super::audio_types::HandleC;

/// Mirrors `VoxelAnimationKey`: a keyframe with its event name as a span of the
/// text of the clip.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeyC {
    /// The time in seconds.
    pub time: f32,
    /// The value of a position or scale key.
    pub vector: [f32; 3],
    /// The value of a rotation key as x, y, z and w.
    pub rotation: [f32; 4],
    /// Nonzero for a set active flag.
    pub flag: u32,
    /// The easing family.
    pub transition: u32,
    /// The eased end.
    pub ease: u32,
    /// Where the event name starts in the text.
    pub event_offset: u32,
    /// The length of the event name.
    pub event_length: u32,
}

/// Mirrors `VoxelAnimationTrack`: a track and the number of keys it owns.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TrackC {
    /// The property driven.
    pub kind: u32,
    /// How values between keys are found.
    pub interpolation: u32,
    /// Nonzero for an enabled track.
    pub enabled: u32,
    /// How many of the keys, in order, belong to the track.
    pub key_count: u32,
    /// Where the target starts in the text.
    pub target_offset: u32,
    /// The length of the target.
    pub target_length: u32,
}

/// Mirrors `VoxelAnimationMarker`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkerC {
    /// The time in seconds.
    pub time: f32,
    /// Where the name starts in the text.
    pub name_offset: u32,
    /// The length of the name.
    pub name_length: u32,
}

/// Mirrors `VoxelAnimationClipShape`.
#[repr(C)]
pub struct ClipShapeC {
    /// The length in seconds.
    pub duration: f32,
    /// What happens at the end.
    pub loop_mode: u32,
    /// The tracks.
    pub tracks: *const TrackC,
    /// The number of tracks.
    pub track_count: usize,
    /// The keys of every track, in track order.
    pub keys: *const KeyC,
    /// The number of keys.
    pub key_count: usize,
    /// The markers.
    pub markers: *const MarkerC,
    /// The number of markers.
    pub marker_count: usize,
    /// The bytes every span of the clip points into.
    pub text: *const u8,
    /// The number of bytes.
    pub text_length: usize,
}

/// Mirrors `VoxelAnimationSample`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SampleC {
    /// The property.
    pub kind: u32,
    /// Nonzero for a set flag.
    pub flag: u32,
    /// The value of a position or scale.
    pub vector: [f32; 3],
    /// The value of a rotation as x, y, z and w.
    pub rotation: [f32; 4],
    /// Where the target starts in the text.
    pub target_offset: u32,
    /// The length of the target.
    pub target_length: u32,
}

/// Mirrors `VoxelAnimationTrigger`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TriggerC {
    /// The time of the key.
    pub time: f32,
    /// Where the clip name starts in the text.
    pub clip_offset: u32,
    /// The length of the clip name.
    pub clip_length: u32,
    /// Where the target starts in the text.
    pub target_offset: u32,
    /// The length of the target.
    pub target_length: u32,
    /// Where the event name starts in the text.
    pub event_offset: u32,
    /// The length of the event name.
    pub event_length: u32,
}

/// Mirrors `VoxelAnimationStatusChange`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StatusChangeC {
    /// Zero for started, one for finished.
    pub status: u32,
    /// Where the clip name starts in the text.
    pub clip_offset: u32,
    /// The length of the clip name.
    pub clip_length: u32,
}

/// Mirrors `VoxelAnimationPlayOptions`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlayOptionsC {
    /// The blend time, or the configured one when negative.
    pub blend_seconds: f32,
    /// The signed speed of the clip.
    pub speed: f32,
    /// Nonzero to start at the end of the clip.
    pub from_end: u32,
}

/// Mirrors `VoxelAnimationRange`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RangeC {
    /// Where the span starts.
    pub from: f32,
    /// Where the span ends.
    pub to: f32,
    /// The lower bound of the section the span wraps within.
    pub low: f32,
    /// The upper bound of the section the span wraps within.
    pub high: f32,
    /// Nonzero when the span wrapped around a loop.
    pub wrapped: u32,
}

/// Mirrors `VoxelAnimationPlayerState`: everything a player exposes by value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlayerStateC {
    /// Bit 0 enabled, 1 playing, 2 finished, 3 capture pending, 4 auto capture,
    /// 5 section wanted, 6 section active.
    pub flags: u32,
    /// The global speed multiplier.
    pub speed_scale: f32,
    /// The signed speed of the current playback including the scale.
    pub playing_speed: f32,
    /// The blend time of pairs without their own.
    pub default_blend_seconds: f32,
    /// The duration of automatic capture blends.
    pub auto_capture_duration: f32,
    /// The easing family of automatic capture blends.
    pub auto_capture_transition: u32,
    /// The eased end of automatic capture blends.
    pub auto_capture_ease: u32,
    /// The playback position in seconds.
    pub position: f32,
    /// The length of the current clip in seconds.
    pub length: f32,
    /// The clip currently playing.
    pub current_clip: HandleC,
    /// The start of the resolved section.
    pub section_from: f32,
    /// The end of the resolved section.
    pub section_to: f32,
    /// The root motion translation of the last advance.
    pub root_motion_position: [f32; 3],
    /// The root motion rotation of the last advance.
    pub root_motion_rotation: [f32; 4],
    /// The root motion translation since the last reset.
    pub root_total_position: [f32; 3],
    /// The root motion rotation since the last reset.
    pub root_total_rotation: [f32; 4],
    /// The count of changes to the strings the player holds.
    pub text_revision: u32,
    /// The samples the last advance produced.
    pub sample_count: u32,
    /// The triggers the last advance fired.
    pub trigger_count: u32,
    /// The status changes the last advance reported.
    pub status_count: u32,
    /// The bytes the outputs' spans point into.
    pub output_text_length: u32,
}

/// Mirrors `VoxelAnimationOutputs`: caller-owned arrays for the outputs of an
/// advance.
#[repr(C)]
pub struct OutputsC {
    /// Receives the samples.
    pub samples: *mut SampleC,
    /// The samples that fit.
    pub sample_capacity: usize,
    /// Receives the triggers.
    pub triggers: *mut TriggerC,
    /// The triggers that fit.
    pub trigger_capacity: usize,
    /// Receives the status changes.
    pub status: *mut StatusChangeC,
    /// The status changes that fit.
    pub status_capacity: usize,
    /// Receives the bytes the spans point into.
    pub text: *mut u8,
    /// The bytes that fit.
    pub text_capacity: usize,
}

/// Reads a string from a span of a text; a span outside the text is empty.
pub fn string_at(text: &[u8], offset: u32, length: u32) -> String {
    let start = offset as usize;
    let end = start.saturating_add(length as usize);
    text.get(start..end)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

impl KeyC {
    /// Reads a key; its event name is a span of `text`.
    pub fn to_key(self, text: &[u8]) -> Key {
        Key {
            time: self.time,
            vector: Vec3::from_array(self.vector),
            rotation: Quat::from_array(self.rotation),
            flag: self.flag != 0,
            event: string_at(text, self.event_offset, self.event_length),
            easing: Easing {
                transition: Transition::from_code(self.transition),
                ease: Ease::from_code(self.ease),
            },
        }
    }
}

impl From<RangeC> for Range {
    /// Reads a range from its C layout.
    fn from(value: RangeC) -> Self {
        Self {
            from: value.from,
            to: value.to,
            low: value.low,
            high: value.high,
            wrapped: value.wrapped != 0,
        }
    }
}

impl From<PlayOptionsC> for PlayOptions {
    /// Reads play options from their C layout.
    fn from(value: PlayOptionsC) -> Self {
        Self {
            blend_seconds: value.blend_seconds,
            speed: value.speed,
            from_end: value.from_end != 0,
        }
    }
}

/// Builds a clip from its C shape.
///
/// The keys are taken track by track; a shape that claims more keys than it
/// holds yields tracks with the keys that exist.
pub fn clip_from_shape(
    tracks: &[TrackC],
    keys: &[KeyC],
    markers: &[MarkerC],
    text: &[u8],
    duration: f32,
    loop_mode: u32,
) -> Clip {
    let mut remaining = keys.iter();
    let tracks = tracks
        .iter()
        .map(|track| Track {
            kind: TrackKind::from_code(track.kind),
            interpolation: Interpolation::from_code(track.interpolation),
            target: string_at(text, track.target_offset, track.target_length),
            enabled: track.enabled != 0,
            keys: remaining
                .by_ref()
                .take(track.key_count as usize)
                .map(|key| key.to_key(text))
                .collect(),
        })
        .collect();
    let markers = markers
        .iter()
        .map(|marker| Marker {
            name: string_at(text, marker.name_offset, marker.name_length),
            time: marker.time,
        })
        .collect();
    Clip {
        duration,
        loop_mode: LoopMode::from_code(loop_mode),
        tracks,
        markers,
    }
}

/// The sizes the C++ bridge asserts.
const _: () = {
    assert!(size_of::<KeyC>() == 52);
    assert!(size_of::<TrackC>() == 24);
    assert!(size_of::<MarkerC>() == 12);
    assert!(size_of::<ClipShapeC>() == 72);
    assert!(size_of::<SampleC>() == 44);
    assert!(size_of::<TriggerC>() == 28);
    assert!(size_of::<StatusChangeC>() == 12);
    assert!(size_of::<PlayOptionsC>() == 12);
    assert!(size_of::<RangeC>() == 20);
    assert!(size_of::<PlayerStateC>() == 128);
    assert!(size_of::<OutputsC>() == 64);
};
