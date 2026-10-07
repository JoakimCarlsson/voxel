//! Cuboid shapes and the references that name a shape of a body.
//!
//! The oriented box is called [`Cuboid`] because `Box` would shadow the
//! standard type; the other items are named for their role in this module
//! (`Index`, `Ref`, `Pair`), so each is used as `shape::Index`, `shape::Ref`
//! or `shape::Pair`.

use std::sync::Arc;

use voxel_math::{Transform, Vec3};

use crate::body::{RigidHandle, StaticHandle};
use crate::material::Material;
use crate::voxels::VoxelCollision;

/// Index of a shape in a body.
pub type Index = u32;

/// Smallest half extent a body keeps on any axis of a box.
pub const MIN_HALF_EXTENT: f32 = 0.001;

/// An oriented box collision shape, or the box that bounds a voxel grid whose
/// solid cells collide in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Cuboid {
    /// Half size along each local axis.
    pub half_extents: Vec3,
    /// Pose of the box in body space.
    pub transform: Transform,
    /// Surface and mass properties; a voxel shape takes them from its cells.
    pub material: Material,
    /// The voxel grid the box bounds, when the shape is not a plain box.
    pub voxels: Option<Arc<VoxelCollision>>,
}

impl Cuboid {
    /// Builds the shape of a voxel grid placed in body space by `transform`,
    /// whose box is the extent of the grid.
    pub fn from_voxels(voxels: Arc<VoxelCollision>, transform: Transform) -> Self {
        Self {
            half_extents: voxels.half_extents(),
            transform,
            material: Material::default(),
            voxels: Some(voxels),
        }
    }
}

impl Default for Cuboid {
    /// Returns a unit cube at the body origin with the default material.
    fn default() -> Self {
        Self {
            half_extents: Vec3::new(0.5, 0.5, 0.5),
            transform: Transform::IDENTITY,
            material: Material::default(),
            voxels: None,
        }
    }
}

/// Returns a copy of a shape with every half extent raised to at least
/// [`MIN_HALF_EXTENT`].
pub(crate) fn clamped(shape: &Cuboid) -> Cuboid {
    let mut result = shape.clone();
    result.half_extents =
        result
            .half_extents
            .max(Vec3::new(MIN_HALF_EXTENT, MIN_HALF_EXTENT, MIN_HALF_EXTENT));
    result
}

/// Names one shape of either a rigid or a static body. A reference to a static
/// shape has a valid `fixed` handle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ref {
    /// Rigid body that owns the shape, when it is not static.
    pub rigid: RigidHandle,
    /// Static body that owns the shape, when it is static.
    pub fixed: StaticHandle,
    /// Index of the shape in its body.
    pub shape: Index,
}

impl Ref {
    /// Tells whether the shape belongs to a static body.
    pub const fn is_static(&self) -> bool {
        self.fixed.valid()
    }
}

/// Two shapes that may collide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pair {
    /// First shape.
    pub a: Ref,
    /// Second shape.
    pub b: Ref,
}

/// Packs a shape reference into 32 bits: the static flag, 19 bits of body
/// index and 12 bits of shape index.
pub const fn pack(reference: Ref) -> u32 {
    let body = if reference.is_static() {
        reference.fixed.index
    } else {
        reference.rigid.index
    };
    let flag = if reference.is_static() {
        0x8000_0000
    } else {
        0
    };
    flag | ((body & 0x7FFFF) << 12) | (reference.shape & 0xFFF)
}

/// Builds the order-independent 64-bit key of a pair, the smaller packed
/// reference in the high half.
pub const fn pair_key(pair: Pair) -> u64 {
    let pa = pack(pair.a);
    let pb = pack(pair.b);
    let lo = if pa < pb { pa } else { pb };
    let hi = if pa < pb { pb } else { pa };
    ((lo as u64) << 32) | hi as u64
}
