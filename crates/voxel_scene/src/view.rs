//! The limits the setters of lights and the world volume apply, the basis that
//! faces a light along a direction, and the volume's size in voxels.

use voxel_math::{Basis, Transform, Vec3, select_clamp, select_max};

use crate::camera::looking_at;

/// The least range of a point or spot light.
const MIN_RANGE: f32 = 0.001;

/// The greatest range of a point or spot light.
const MAX_RANGE: f32 = 4096.0;

/// The greatest emitter radius.
const MAX_SIZE: f32 = 100.0;

/// The least cone angle of a spot light in degrees.
const MIN_SPOT_ANGLE: f32 = 0.5;

/// The greatest cone angle of a spot light in degrees.
const MAX_SPOT_ANGLE: f32 = 89.9;

/// The greatest angular size of a directional light in degrees.
const MAX_ANGULAR_SIZE: f32 = 90.0;

/// Above this the direction of a light counts as parallel to the up axis.
const PARALLEL_THRESHOLD: f32 = 0.999;

/// The edge of a voxel in metres.
const VOXEL_SIZE: f32 = 0.1;

/// The multiple the world volume's dimensions are rounded up to.
const ALIGNMENT: u32 = 8;

/// The greatest dimension of the world volume.
const MAX_DIM: u32 = 1024;

/// The setting of a light a limit applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Energy, never negative.
    Energy,
    /// Angular size of a directional light.
    AngularSize,
    /// Range of a point or spot light.
    Range,
    /// Emitter radius of a point or spot light.
    Size,
    /// Cone angle of a spot light.
    SpotAngle,
    /// Cone softness of a spot light.
    SpotBlend,
}

/// Applies the limit of a setting to a value.
pub fn clamp_light(limit: Limit, value: f32) -> f32 {
    match limit {
        Limit::Energy => select_max(value, 0.0),
        Limit::AngularSize => select_clamp(value, 0.0, MAX_ANGULAR_SIZE),
        Limit::Range => select_clamp(value, MIN_RANGE, MAX_RANGE),
        Limit::Size => select_clamp(value, 0.0, MAX_SIZE),
        Limit::SpotAngle => select_clamp(value, MIN_SPOT_ANGLE, MAX_SPOT_ANGLE),
        Limit::SpotBlend => select_clamp(value, 0.0, 1.0),
    }
}

/// The basis that faces a light along a direction from a position.
pub fn light_facing(origin: Vec3, world_direction: Vec3) -> Basis {
    let direction = world_direction.normalize();
    let up = if direction.dot(Vec3::new(0.0, 1.0, 0.0)).abs() > PARALLEL_THRESHOLD {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let facing: Transform = looking_at(origin, origin + direction, up);
    facing.basis
}

/// A world extent in voxels, rounded up to the alignment and capped.
fn axis_dims(extent: f32) -> u32 {
    let voxels = extent / VOXEL_SIZE;
    let rounded = select_max(voxels, ALIGNMENT as f32) as u32;
    let aligned = rounded.div_ceil(ALIGNMENT) * ALIGNMENT;
    aligned.min(MAX_DIM)
}

/// The dimensions in voxels of a world volume of a size in metres.
pub fn volume_dims(size: Vec3) -> [u32; 3] {
    [axis_dims(size.x), axis_dims(size.y), axis_dims(size.z)]
}

/// The size in metres of a world volume of dimensions in voxels.
pub fn volume_size(dims: [u32; 3]) -> Vec3 {
    Vec3::new(
        dims[0] as f32 * VOXEL_SIZE,
        dims[1] as f32 * VOXEL_SIZE,
        dims[2] as f32 * VOXEL_SIZE,
    )
}
