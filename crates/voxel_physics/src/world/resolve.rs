//! Read-only access to the boxes of both body kinds by shape reference.

use crate::body::RigidTag;
use crate::body::StaticTag;
use crate::shape;
use crate::shape::Cuboid;
use voxel_slot::tagged::SlotMap;

use crate::body::{Rigid, Static};
use crate::collision::{BoxPose, world_pose};
use voxel_math::Vec3;

/// Returns how far a rigid body is expected to move in a step of `dt`
/// seconds: its velocity with the step's gravity added, times the step.
pub(crate) fn rigid_travel(body: &Rigid, gravity: Vec3, dt: f32) -> Vec3 {
    (body.linear_velocity() + gravity * (body.gravity_scale() * dt)) * dt
}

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

    /// Returns how far the body of a shape is expected to move in a step of
    /// `dt` seconds under `gravity`; a static body moves at its kinematic
    /// velocity.
    pub fn travel_of(&self, reference: shape::Ref, gravity: Vec3, dt: f32) -> Vec3 {
        if reference.is_static() {
            self.static_bodies.at(reference.fixed).linear_velocity() * dt
        } else {
            rigid_travel(self.rigid_bodies.at(reference.rigid), gravity, dt)
        }
    }

    /// Returns how far a point of a shape can move in a step of `dt` seconds
    /// by its body turning: the angular speed of the body times the step
    /// times the diagonal of the shape, the farthest a point of it lies from
    /// a centre of mass within it.
    pub fn arc_of(&self, reference: shape::Ref, dt: f32) -> f32 {
        let (speed, shape) = if reference.is_static() {
            let body = self.static_bodies.at(reference.fixed);
            (
                body.angular_velocity().length(),
                &body.boxes()[reference.shape as usize],
            )
        } else {
            let body = self.rigid_bodies.at(reference.rigid);
            (
                body.angular_velocity().length(),
                &body.boxes()[reference.shape as usize],
            )
        };
        speed * dt * (2.0 * shape.half_extents.length())
    }
}
