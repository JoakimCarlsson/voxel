//! Read-only access to the boxes of both body kinds by shape reference.

use crate::body::RigidTag;
use crate::body::StaticTag;
use crate::shape;
use crate::shape::Cuboid;
use voxel_slot::tagged::SlotMap;

use crate::body::{Rigid, Static};
use crate::collision::{BoxPose, world_pose};

/// Borrowed view of the rigid and static bodies that resolves shape
/// references to boxes and world poses. It borrows only the body storage, so
/// it can coexist with mutable borrows of the other world state.
#[derive(Clone, Copy)]
pub(crate) struct ShapeLookup<'a> {
    /// Rigid bodies.
    pub rigid_bodies: &'a SlotMap<Rigid, RigidTag>,
    /// Static bodies.
    pub static_bodies: &'a SlotMap<Static, StaticTag>,
}

impl ShapeLookup<'_> {
    /// Returns the stored box of a shape in body space.
    pub fn shape_of(&self, reference: shape::Ref) -> &Cuboid {
        if reference.is_static() {
            &self.static_bodies.at(reference.fixed).boxes()[reference.shape as usize]
        } else {
            &self.rigid_bodies.at(reference.rigid).boxes()[reference.shape as usize]
        }
    }

    /// Returns the world pose of a shape.
    pub fn pose_of(&self, reference: shape::Ref) -> BoxPose {
        if reference.is_static() {
            let body = self.static_bodies.at(reference.fixed);
            world_pose(body.transform(), &body.boxes()[reference.shape as usize])
        } else {
            let body = self.rigid_bodies.at(reference.rigid);
            world_pose(body.transform(), &body.boxes()[reference.shape as usize])
        }
    }
}
