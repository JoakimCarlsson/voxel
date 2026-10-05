//! The audio mathematics calls: zones, environments and unit conversions.
//! Every argument is a scalar or a pointer to a caller-owned `repr(C)` struct,
//! and every call is a pure function of them.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become references"
)]

use voxel_audio::{Environment, ZoneVolume};
use voxel_math::{Basis, Transform, Vec3};

use super::audio_types::EnvironmentC;

/// A vector as three floats, mirrored by `float[3]` in C++.
type Vector = [f32; 3];

/// Mirrors `VoxelAudioZone` in C++.
#[repr(C)]
pub struct ZoneC {
    /// Nonzero when the zone has any effect.
    enabled: u32,
    /// The basis columns x, y and z.
    basis: [Vector; 3],
    /// The box origin.
    origin: Vector,
    /// The half size of the box along each local axis.
    half_extents: Vector,
    /// The width of the soft edge in metres.
    transition_distance: f32,
}

impl From<&ZoneC> for ZoneVolume {
    /// Reads a zone from its C layout.
    fn from(value: &ZoneC) -> Self {
        let [x, y, z] = value.basis.map(Vec3::from_array);
        Self {
            enabled: value.enabled != 0,
            transform: Transform {
                basis: Basis::new(x, y, z),
                origin: Vec3::from_array(value.origin),
            },
            half_extents: Vec3::from_array(value.half_extents),
            transition_distance: value.transition_distance,
        }
    }
}

/// Linearly interpolates between two environments.
///
/// # Safety
///
/// `from` and `to` must point to valid, readable [`EnvironmentC`] values and
/// `result` to a writable one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_blend(
    from: *const EnvironmentC,
    to: *const EnvironmentC,
    weight: f32,
    result: *mut EnvironmentC,
) {
    // SAFETY: the caller guarantees `from` and `to` are valid for reads.
    let (from, to) = unsafe { (Environment::from(&*from), Environment::from(&*to)) };
    let blended = voxel_audio::blend(&from, &to, weight);
    // SAFETY: the caller guarantees `result` is valid for writes.
    unsafe { result.write(blended.into()) };
}

/// How strongly a position is inside a zone.
///
/// # Safety
///
/// `zone` must point to a valid, readable [`ZoneC`] and `position` to three
/// readable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_zone_weight(
    zone: *const ZoneC,
    position: *const Vector,
) -> f32 {
    // SAFETY: the caller guarantees both pointers are valid for reads.
    let (zone, position) = unsafe { (ZoneVolume::from(&*zone), *position) };
    zone.weight_at(Vec3::from_array(position))
}

/// Converts decibels to a linear gain.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_decibels_to_gain(decibels: f32) -> f32 {
    voxel_audio::decibels_to_gain(decibels)
}

/// Converts a linear gain to decibels.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_gain_to_decibels(gain: f32) -> f32 {
    voxel_audio::gain_to_decibels(gain)
}

/// Converts seconds to a frame count.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_frames_from_seconds(seconds: f64, sample_rate: u32) -> i64 {
    voxel_audio::frames_from_seconds(seconds, sample_rate)
}

/// Converts a frame count to seconds.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_seconds_from_frames(frames: i64, sample_rate: u32) -> f64 {
    voxel_audio::seconds_from_frames(frames, sample_rate)
}

/// Hashes a bus name to its identifier.
///
/// # Safety
///
/// `name` must be readable for `length` bytes, or `length` must be zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_bus_id(name: *const u8, length: usize) -> u32 {
    let bytes: &[u8] = if length == 0 {
        &[]
    } else {
        // SAFETY: the caller guarantees `name` is readable for `length` bytes.
        unsafe { std::slice::from_raw_parts(name, length) }
    };
    voxel_audio::bus_id(bytes)
}
