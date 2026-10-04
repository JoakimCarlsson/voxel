//! The animation calls that need no world: easing, sampling and the keys a
//! span of playback passes over. Every call is a pure function of its
//! arguments, which are scalars and pointers to caller-owned arrays.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::slice;

use voxel_animation::{Ease, Easing, Transition};
use voxel_animation::{
    Interpolation, Key, Range, ease_curve, keys_in_range, sample_flag, sample_rotation,
    sample_vector,
};
use voxel_math::{Quat, Vec3};

use super::animation_types::{KeyC, RangeC};

/// Reads keys from their C layout; the keys carry no event names.
///
/// # Safety
///
/// When `count` is not zero, `keys` must be valid for reads of `count` keys.
unsafe fn keys_of(keys: *const KeyC, count: usize) -> Vec<Key> {
    if keys.is_null() || count == 0 {
        return Vec::new();
    }
    // SAFETY: guaranteed by the caller.
    let keys = unsafe { slice::from_raw_parts(keys, count) };
    keys.iter().map(|key| key.to_key(&[])).collect()
}

/// Evaluates an easing curve.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_ease_curve(blend: f32, transition: u32, ease: u32) -> f32 {
    ease_curve(
        blend,
        Easing {
            transition: Transition::from_code(transition),
            ease: Ease::from_code(ease),
        },
    )
}

/// Samples a position or scale track.
///
/// # Safety
///
/// `keys` must hold `count` keys; `fallback` and `result` must point to three
/// floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_sample_vector(
    keys: *const KeyC,
    count: usize,
    interpolation: u32,
    time: f32,
    fallback: *const [f32; 3],
    result: *mut [f32; 3],
) {
    if fallback.is_null() || result.is_null() {
        return;
    }
    // SAFETY: the caller guarantees the arrays and pointers are valid.
    let (keys, fallback) = unsafe { (keys_of(keys, count), Vec3::from_array(*fallback)) };
    let value = sample_vector(
        &keys,
        Interpolation::from_code(interpolation),
        time,
        fallback,
    );
    // SAFETY: the caller guarantees `result` is writable.
    unsafe { result.write(value.to_array()) };
}

/// Samples a rotation track.
///
/// # Safety
///
/// `keys` must hold `count` keys; `fallback` and `result` must point to four
/// floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_sample_rotation(
    keys: *const KeyC,
    count: usize,
    interpolation: u32,
    time: f32,
    fallback: *const [f32; 4],
    result: *mut [f32; 4],
) {
    if fallback.is_null() || result.is_null() {
        return;
    }
    // SAFETY: the caller guarantees the arrays and pointers are valid.
    let (keys, fallback) = unsafe { (keys_of(keys, count), Quat::from_array(*fallback)) };
    let value = sample_rotation(
        &keys,
        Interpolation::from_code(interpolation),
        time,
        fallback,
    );
    // SAFETY: the caller guarantees `result` is writable.
    unsafe { result.write(value.to_array()) };
}

/// Samples an active track; returns the flag as zero or one.
///
/// # Safety
///
/// `keys` must hold `count` keys.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_sample_flag(
    keys: *const KeyC,
    count: usize,
    time: f32,
    fallback: u32,
) -> u32 {
    // SAFETY: the caller guarantees `keys` holds `count` keys.
    let keys = unsafe { keys_of(keys, count) };
    u32::from(sample_flag(&keys, time, fallback != 0))
}

/// Lists the keys a playback range passed over; returns the full count.
///
/// # Safety
///
/// `keys` must hold `count` keys, `range` must be valid for reads and `output`
/// must be valid for writes of `capacity` indices.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_keys_in_range(
    keys: *const KeyC,
    count: usize,
    range: *const RangeC,
    output: *mut u64,
    capacity: usize,
) -> usize {
    // SAFETY: the caller guarantees `range` is valid for reads.
    let Some(range) = (unsafe { range.as_ref().copied() }) else {
        return 0;
    };
    // SAFETY: the caller guarantees `keys` holds `count` keys.
    let keys = unsafe { keys_of(keys, count) };
    let found = keys_in_range(&keys, &Range::from(range));
    for (index, key) in found.iter().take(capacity).enumerate() {
        if !output.is_null() {
            // SAFETY: `index` is below `capacity`, which the caller guarantees
            // is writable.
            unsafe { output.add(index).write(*key as u64) };
        }
    }
    found.len()
}
