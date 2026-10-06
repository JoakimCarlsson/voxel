//! Sampling of tracks at a time, and the keys a span of playback passes over.

use voxel_math::{Quat, Vec3, clamp};

use crate::clip::{Interpolation, Key, TrackKind};
use crate::easing::ease_curve;

/// The value a track produced for one target and property.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// The entity path the value applies to.
    pub target: String,
    /// The property.
    pub kind: TrackKind,
    /// The value of a position or scale.
    pub vector: Vec3,
    /// The value of a rotation.
    pub rotation: Quat,
    /// The value of an active flag.
    pub flag: bool,
}

impl Default for Sample {
    /// A position sample of nothing, with an identity rotation and a set flag.
    fn default() -> Self {
        Self {
            target: String::new(),
            kind: TrackKind::Position,
            vector: Vec3::default(),
            rotation: Quat::IDENTITY,
            flag: true,
        }
    }
}

/// An event key that playback passed over.
#[derive(Clone, Debug, PartialEq)]
pub struct Trigger {
    /// The clip that was playing.
    pub clip: String,
    /// The entity path of the event track.
    pub target: String,
    /// The event name.
    pub event: String,
    /// The time of the key.
    pub time: f32,
}

/// A span of playback time, possibly wrapping across a loop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    /// Where the span starts.
    pub from: f32,
    /// Where the span ends.
    pub to: f32,
    /// The lower bound of the section the span wraps within.
    pub low: f32,
    /// The upper bound of the section the span wraps within.
    pub high: f32,
    /// Whether the span wrapped around a loop.
    pub wrapped: bool,
}

/// The pair of keys around a time and the eased blend between them.
struct KeySpan {
    /// The earlier key.
    before: usize,
    /// The later key.
    after: usize,
    /// The eased blend from the earlier to the later.
    blend: f32,
}

/// The index of the first key strictly after a time, or the key count.
fn upper_key(keys: &[Key], time: f32) -> usize {
    keys.iter().take_while(|key| key.time <= time).count()
}

/// Flips a quaternion onto the hemisphere of a reference.
fn aligned(reference: Quat, value: Quat) -> Quat {
    if reference.dot(value) < 0.0 {
        value.negated()
    } else {
        value
    }
}

/// A Catmull-Rom segment of one component.
fn catmull_rom(before: f32, start: f32, end: f32, after: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * start)
        + ((end - before) * t)
        + (((2.0 * before) - (5.0 * start) + (4.0 * end) - after) * t2)
        + ((-before + (3.0 * start) - (3.0 * end) + after) * t3))
}

/// The key a step away from an index, clamped to the track.
fn neighbour(count: usize, index: usize, step: isize) -> usize {
    let last = isize::try_from(count).unwrap_or(isize::MAX).max(1) - 1;
    let wanted = isize::try_from(index)
        .unwrap_or(isize::MAX)
        .saturating_add(step);
    usize::try_from(wanted.clamp(0, last)).unwrap_or(0)
}

/// The keys around a time, clamping to the first or last key outside them.
fn span_at(keys: &[Key], time: f32) -> Option<KeySpan> {
    if keys.is_empty() {
        return None;
    }
    let next = upper_key(keys, time);
    if next == 0 {
        return Some(KeySpan {
            before: 0,
            after: 0,
            blend: 0.0,
        });
    }
    if next >= keys.len() {
        let last = keys.len() - 1;
        return Some(KeySpan {
            before: last,
            after: last,
            blend: 0.0,
        });
    }
    let earlier = &keys[next - 1];
    let start = earlier.time;
    let end = keys[next].time;
    let width = end - start;
    let blend = if width > 0.0 {
        (time - start) / width
    } else {
        0.0
    };
    Some(KeySpan {
        before: next - 1,
        after: next,
        blend: ease_curve(clamp(blend, 0.0, 1.0), earlier.easing),
    })
}

/// Samples a position or scale track.
pub fn sample_vector(
    keys: &[Key],
    interpolation: Interpolation,
    time: f32,
    fallback: Vec3,
) -> Vec3 {
    let Some(span) = span_at(keys, time) else {
        return fallback;
    };
    let before = keys[span.before].vector;
    if interpolation == Interpolation::Nearest || span.before == span.after {
        return before;
    }
    let after = keys[span.after].vector;
    if interpolation == Interpolation::Cubic {
        let earlier = keys[neighbour(keys.len(), span.before, -1)].vector;
        let later = keys[neighbour(keys.len(), span.after, 1)].vector;
        return Vec3::new(
            catmull_rom(earlier.x, before.x, after.x, later.x, span.blend),
            catmull_rom(earlier.y, before.y, after.y, later.y, span.blend),
            catmull_rom(earlier.z, before.z, after.z, later.z, span.blend),
        );
    }
    before.lerp(after, span.blend)
}

/// Samples a rotation track.
pub fn sample_rotation(
    keys: &[Key],
    interpolation: Interpolation,
    time: f32,
    fallback: Quat,
) -> Quat {
    let Some(span) = span_at(keys, time) else {
        return fallback;
    };
    let before = keys[span.before].rotation;
    if interpolation == Interpolation::Nearest || span.before == span.after {
        return before;
    }
    let after = aligned(before, keys[span.after].rotation);
    if interpolation == Interpolation::Cubic {
        let earlier = aligned(
            before,
            keys[neighbour(keys.len(), span.before, -1)].rotation,
        );
        let later = aligned(after, keys[neighbour(keys.len(), span.after, 1)].rotation);
        return Quat::new(
            catmull_rom(earlier.x, before.x, after.x, later.x, span.blend),
            catmull_rom(earlier.y, before.y, after.y, later.y, span.blend),
            catmull_rom(earlier.z, before.z, after.z, later.z, span.blend),
            catmull_rom(earlier.w, before.w, after.w, later.w, span.blend),
        )
        .normalized();
    }
    before.slerp(after, span.blend)
}

/// Samples an active track: the flag of the key at or before the time.
pub fn sample_flag(keys: &[Key], time: f32, fallback: bool) -> bool {
    match span_at(keys, time) {
        Some(span) => keys[span.before].flag,
        None => fallback,
    }
}

/// Collects the indices of the keys a playback range passed over, in playback
/// order.
pub fn keys_in_range(keys: &[Key], range: &Range) -> Vec<usize> {
    let mut found = Vec::new();
    let forward = |found: &mut Vec<usize>, from: f32, to: f32| {
        for (index, key) in keys.iter().enumerate() {
            if key.time > from && key.time <= to {
                found.push(index);
            }
        }
    };
    let backward = |found: &mut Vec<usize>, from: f32, to: f32| {
        for (index, key) in keys.iter().enumerate().rev() {
            if key.time < from && key.time >= to {
                found.push(index);
            }
        }
    };
    if !range.wrapped {
        if range.to >= range.from {
            forward(&mut found, range.from, range.to);
        } else {
            backward(&mut found, range.from, range.to);
        }
        return found;
    }
    if range.to < range.from {
        forward(&mut found, range.from, range.high);
        forward(&mut found, range.low - 1.0, range.to);
        return found;
    }
    backward(&mut found, range.from, range.low);
    backward(&mut found, range.high + 1.0, range.to);
    found
}
