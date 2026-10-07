//! A plain snapshot of the state of a rigid body that a mirror reads in bulk.

use voxel_math::{Basis, Quat, Transform, Vec3};

use crate::body::Rigid;

/// Bit of [`RigidState::flags`] that is set while the body takes part in
/// simulation.
pub const FLAG_SIMULATED: u32 = 1;

/// Bit of [`RigidState::flags`] that is set while the body may fall asleep.
pub const FLAG_CAN_SLEEP: u32 = 1 << 1;

/// Bit of [`RigidState::flags`] that is set while continuous collision
/// detection is enabled for the body.
pub const FLAG_BULLET: u32 = 1 << 2;

/// Bit of [`RigidState::flags`] that is set while the body is asleep.
pub const FLAG_SLEEPING: u32 = 1 << 3;

/// Bit of [`RigidState::flags`] that is set while the body has shapes with
/// positive mass and so can collide.
pub const FLAG_COLLIDABLE: u32 = 1 << 4;

/// Bit of [`RigidState::flags`] that is set while the body is debris and does
/// not collide with other debris.
pub const FLAG_DEBRIS: u32 = 1 << 5;

/// The state of a rigid body that a mirror reads, as plain fields with a fixed
/// layout and no padding: every field is four bytes wide or a group of such.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct RigidState {
    /// Body pose.
    pub transform: Transform,
    /// Orientation the basis of the pose is derived from.
    pub rotation: Quat,
    /// Linear velocity.
    pub linear_velocity: Vec3,
    /// Angular velocity.
    pub angular_velocity: Vec3,
    /// Mass in kilograms.
    pub mass: f32,
    /// Inverse mass.
    pub inverse_mass: f32,
    /// Centre of mass in body space.
    pub center_of_mass: Vec3,
    /// Inertia tensor in body space.
    pub inertia: Basis,
    /// Inverse inertia tensor in world space.
    pub inverse_inertia_world: Basis,
    /// The `FLAG_*` bits.
    pub flags: u32,
    /// Representative island body slot.
    pub island: u32,
    /// Velocity measure the sleep test last computed.
    pub sleep_velocity: f32,
    /// Multiplier applied to gravity.
    pub gravity_scale: f32,
    /// Linear damping.
    pub linear_damp: f32,
    /// Angular damping.
    pub angular_damp: f32,
    /// Force applied every step.
    pub constant_force: Vec3,
    /// Torque applied every step.
    pub constant_torque: Vec3,
}

impl Rigid {
    /// Reads the state of the body as one plain record.
    pub fn state(&self) -> RigidState {
        let mut flags = 0;
        if self.simulated {
            flags |= FLAG_SIMULATED;
        }
        if self.can_sleep {
            flags |= FLAG_CAN_SLEEP;
        }
        if self.bullet {
            flags |= FLAG_BULLET;
        }
        if self.sleeping {
            flags |= FLAG_SLEEPING;
        }
        if self.collidable {
            flags |= FLAG_COLLIDABLE;
        }
        if self.debris {
            flags |= FLAG_DEBRIS;
        }
        RigidState {
            transform: self.transform,
            rotation: self.rotation,
            linear_velocity: self.linear_velocity,
            angular_velocity: self.angular_velocity,
            mass: self.mass,
            inverse_mass: self.inverse_mass,
            center_of_mass: self.center_of_mass,
            inertia: self.inertia,
            inverse_inertia_world: self.inverse_inertia_world,
            flags,
            island: self.island,
            sleep_velocity: self.sleep_velocity,
            gravity_scale: self.gravity_scale,
            linear_damp: self.linear_damp,
            angular_damp: self.angular_damp,
            constant_force: self.constant_force,
            constant_torque: self.constant_torque,
        }
    }
}
