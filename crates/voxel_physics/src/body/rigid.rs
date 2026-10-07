//! Dynamic bodies made of box shapes with mass, velocity and sleep state.

use crate::body;
use crate::shape;
use crate::shape::Cuboid;
use voxel_math::{Basis, Quat, Transform, Vec3, select_max};

use crate::body::{ChangeLog, WorldAccess};

/// A dynamic body made of box shapes with mass, velocity and sleep state.
///
/// The fields the world reads and writes directly are reached through
/// [`WorldAccess`].
#[derive(Debug)]
pub struct Rigid {
    /// Shapes in index order.
    pub(crate) shapes: Vec<Cuboid>,
    /// Body pose.
    pub(crate) transform: Transform,
    /// Orientation the basis of the pose is derived from.
    pub(crate) rotation: Quat,
    /// Linear velocity.
    pub(crate) linear_velocity: Vec3,
    /// Angular velocity.
    pub(crate) angular_velocity: Vec3,
    /// Force accumulated for the next step.
    pub(crate) applied_force: Vec3,
    /// Torque accumulated for the next step.
    pub(crate) applied_torque: Vec3,
    /// Force applied every step.
    pub(crate) constant_force: Vec3,
    /// Torque applied every step.
    pub(crate) constant_torque: Vec3,
    /// Mass that replaces the computed one when positive.
    pub(crate) mass_override: f32,
    /// Mass in kilograms.
    pub(crate) mass: f32,
    /// Reciprocal of the mass.
    pub(crate) inverse_mass: f32,
    /// Centre of mass in body space.
    pub(crate) center_of_mass: Vec3,
    /// Inertia tensor in body space.
    pub(crate) inertia: Basis,
    /// Inverse inertia tensor in body space.
    pub(crate) inverse_inertia_local: Basis,
    /// Inverse inertia tensor in world space.
    pub(crate) inverse_inertia_world: Basis,
    /// Smallest half extent of any shape.
    pub(crate) min_extent: f32,
    /// Per-axis farthest reach of the body from its centre of mass.
    pub(crate) max_extent: Vec3,
    /// Multiplier applied to gravity.
    pub(crate) gravity_scale: f32,
    /// Linear damping.
    pub(crate) linear_damp: f32,
    /// Angular damping.
    pub(crate) angular_damp: f32,
    /// Whether the shapes have positive mass and so can collide.
    pub(crate) collidable: bool,
    /// Whether the body takes part in simulation.
    pub(crate) simulated: bool,
    /// Whether the body may fall asleep.
    pub(crate) can_sleep: bool,
    /// Whether continuous collision detection is enabled.
    pub(crate) bullet: bool,
    /// Whether the body is debris, which does not collide with other debris.
    pub(crate) debris: bool,
    /// Whether the body is asleep.
    pub(crate) sleeping: bool,
    /// Time the body has been below the sleep thresholds.
    pub(crate) sleep_time: f32,
    /// Time the body has been awake since it last woke or was created.
    pub(crate) awake_time: f32,
    /// Motion measure the sleep test last computed.
    pub(crate) sleep_velocity: f32,
    /// Representative island body slot.
    pub(crate) island: u32,
    /// Counter that increments whenever the shapes or simulation flag change.
    pub(crate) shape_generation: u32,
    /// Shape generation the mass properties were computed for.
    pub(crate) mass_generation: u32,
    /// Associated voxel grid.
    pub(crate) voxel_grid: voxel_slot::Handle,
    /// Log the body reports changes to.
    pub(crate) change_log: Option<ChangeLog>,
    /// Slot the body reports to the change log.
    pub(crate) slot: u32,
    /// Whether the slot is already in the change log.
    pub(crate) logged: bool,
}

impl Default for Rigid {
    /// Returns a body with no shapes at the origin, mass 1, simulated, allowed
    /// to sleep and awake.
    fn default() -> Self {
        Self {
            shapes: Vec::new(),
            transform: Transform::IDENTITY,
            rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            applied_force: Vec3::ZERO,
            applied_torque: Vec3::ZERO,
            constant_force: Vec3::ZERO,
            constant_torque: Vec3::ZERO,
            mass_override: 0.0,
            mass: 1.0,
            inverse_mass: 1.0,
            center_of_mass: Vec3::ZERO,
            inertia: Basis::IDENTITY,
            inverse_inertia_local: Basis::IDENTITY,
            inverse_inertia_world: Basis::IDENTITY,
            min_extent: 0.0,
            max_extent: Vec3::ZERO,
            gravity_scale: 1.0,
            linear_damp: 0.0,
            angular_damp: 0.0,
            collidable: false,
            simulated: true,
            can_sleep: true,
            bullet: false,
            debris: false,
            sleeping: false,
            sleep_time: 0.0,
            awake_time: 0.0,
            sleep_velocity: 0.0,
            island: 0,
            shape_generation: 1,
            mass_generation: 0,
            voxel_grid: voxel_slot::Handle::default(),
            change_log: None,
            slot: 0,
            logged: false,
        }
    }
}

impl Rigid {
    /// Creates a body with no shapes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a box shape, raising its half extents to the minimum, and wakes
    /// the body. Returns the index of the new shape.
    pub fn add_box(&mut self, shape: &Cuboid) -> shape::Index {
        self.shapes.push(shape::clamped(shape));
        self.shape_generation = self.shape_generation.wrapping_add(1);
        self.wake();
        (self.shapes.len() - 1) as shape::Index
    }

    /// Removes a shape, shifting later shapes down, and wakes the body.
    pub fn remove_shape(&mut self, index: shape::Index) -> Result<(), body::Error> {
        if index as usize >= self.shapes.len() {
            return Err(body::Error::ShapeIndexOutOfRange);
        }
        self.shapes.remove(index as usize);
        self.shape_generation = self.shape_generation.wrapping_add(1);
        self.wake();
        Ok(())
    }

    /// Removes every shape and wakes the body.
    pub fn clear_shapes(&mut self) {
        self.shapes.clear();
        self.shape_generation = self.shape_generation.wrapping_add(1);
        self.wake();
    }

    /// Returns the number of shapes.
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// Returns the shape at an index.
    pub fn box_shape(&self, index: shape::Index) -> Result<&Cuboid, body::Error> {
        self.shapes
            .get(index as usize)
            .ok_or(body::Error::ShapeIndexOutOfRange)
    }

    /// Returns all shapes in index order.
    pub fn boxes(&self) -> &[Cuboid] {
        &self.shapes
    }

    /// Sets position and orientation, orthonormalising the basis through a
    /// quaternion, and wakes the body.
    pub fn set_transform(&mut self, transform: &Transform) {
        self.rotation = Quat::from_basis(transform.basis);
        self.transform = Transform::new(self.rotation.to_basis(), transform.origin);
        WorldAccess::refresh_world_inertia(self);
        self.wake();
    }

    /// Returns the body transform.
    pub fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the position and wakes the body.
    pub fn set_position(&mut self, position: Vec3) {
        self.transform.origin = position;
        self.wake();
    }

    /// Returns the position.
    pub fn position(&self) -> Vec3 {
        self.transform.origin
    }

    /// Sets the normalised orientation and wakes the body.
    pub fn set_rotation(&mut self, rotation: Quat) {
        self.rotation = rotation.normalize();
        self.transform.basis = self.rotation.to_basis();
        WorldAccess::refresh_world_inertia(self);
        self.wake();
    }

    /// Returns the orientation.
    pub fn rotation(&self) -> Quat {
        self.rotation
    }

    /// Sets the linear velocity and wakes the body.
    pub fn set_linear_velocity(&mut self, velocity: Vec3) {
        self.linear_velocity = velocity;
        self.wake();
    }

    /// Returns the linear velocity.
    pub fn linear_velocity(&self) -> Vec3 {
        self.linear_velocity
    }

    /// Sets the angular velocity and wakes the body.
    pub fn set_angular_velocity(&mut self, velocity: Vec3) {
        self.angular_velocity = velocity;
        self.wake();
    }

    /// Returns the angular velocity.
    pub fn angular_velocity(&self) -> Vec3 {
        self.angular_velocity
    }

    /// Returns the velocity of the body's material at a world position.
    pub fn velocity_at_position(&self, world_position: Vec3) -> Vec3 {
        self.linear_velocity
            + self
                .angular_velocity
                .cross(world_position - self.world_center_of_mass())
    }

    /// Overrides the mass computed from the shapes and wakes the body. A mass
    /// that is not positive, NaN included, is rejected.
    pub fn set_mass(&mut self, kilograms: f32) -> Result<(), body::Error> {
        if kilograms <= 0.0 || kilograms.is_nan() {
            return Err(body::Error::MassNotPositive);
        }
        self.mass_override = kilograms;
        self.mass_generation = 0;
        self.wake();
        Ok(())
    }

    /// Discards the mass override so the mass is computed from the shapes
    /// again, and wakes the body.
    pub fn reset_mass_properties(&mut self) {
        self.mass_override = 0.0;
        self.mass_generation = 0;
        self.wake();
    }

    /// Returns the mass in kilograms.
    pub fn mass(&self) -> f32 {
        self.mass
    }

    /// Returns the inverse mass.
    pub fn inverse_mass(&self) -> f32 {
        self.inverse_mass
    }

    /// Returns the centre of mass in body space.
    pub fn center_of_mass(&self) -> Vec3 {
        self.center_of_mass
    }

    /// Returns the centre of mass in world space.
    pub fn world_center_of_mass(&self) -> Vec3 {
        self.transform.transform_point(self.center_of_mass)
    }

    /// Returns the inertia tensor in body space.
    pub fn inertia(&self) -> &Basis {
        &self.inertia
    }

    /// Returns the inverse inertia tensor in world space.
    pub fn inverse_inertia_world(&self) -> &Basis {
        &self.inverse_inertia_world
    }

    /// Sets the multiplier applied to gravity.
    pub fn set_gravity_scale(&mut self, scale: f32) {
        self.gravity_scale = scale;
    }

    /// Returns the gravity multiplier.
    pub fn gravity_scale(&self) -> f32 {
        self.gravity_scale
    }

    /// Sets the linear damping, clamped to zero or more.
    pub fn set_linear_damp(&mut self, damp: f32) {
        self.linear_damp = select_max(damp, 0.0);
    }

    /// Returns the linear damping.
    pub fn linear_damp(&self) -> f32 {
        self.linear_damp
    }

    /// Sets the angular damping, clamped to zero or more.
    pub fn set_angular_damp(&mut self, damp: f32) {
        self.angular_damp = select_max(damp, 0.0);
    }

    /// Returns the angular damping.
    pub fn angular_damp(&self) -> f32 {
        self.angular_damp
    }

    /// Changes the linear velocity by an impulse through the centre of mass
    /// and wakes the body.
    pub fn apply_central_impulse(&mut self, impulse: Vec3) {
        self.linear_velocity += impulse * self.inverse_mass;
        self.wake();
    }

    /// Applies an impulse at a world position, changing linear and angular
    /// velocity, and wakes the body.
    pub fn apply_impulse(&mut self, impulse: Vec3, world_position: Vec3) {
        self.linear_velocity += impulse * self.inverse_mass;
        self.angular_velocity += self.inverse_inertia_world
            * (world_position - self.world_center_of_mass()).cross(impulse);
        self.wake();
    }

    /// Changes the angular velocity by a torque impulse and wakes the body.
    pub fn apply_torque_impulse(&mut self, impulse: Vec3) {
        self.angular_velocity += self.inverse_inertia_world * impulse;
        self.wake();
    }

    /// Accumulates a force through the centre of mass for the next step and
    /// wakes the body.
    pub fn apply_central_force(&mut self, force: Vec3) {
        self.applied_force += force;
        self.wake();
    }

    /// Accumulates a force at a world position, adding its torque, for the
    /// next step and wakes the body.
    pub fn apply_force(&mut self, force: Vec3, world_position: Vec3) {
        self.applied_force += force;
        self.applied_torque += (world_position - self.world_center_of_mass()).cross(force);
        self.wake();
    }

    /// Accumulates a torque for the next step and wakes the body.
    pub fn apply_torque(&mut self, torque: Vec3) {
        self.applied_torque += torque;
        self.wake();
    }

    /// Sets a force applied every step and wakes the body.
    pub fn set_constant_force(&mut self, force: Vec3) {
        self.constant_force = force;
        self.wake();
    }

    /// Returns the force applied every step.
    pub fn constant_force(&self) -> Vec3 {
        self.constant_force
    }

    /// Sets a torque applied every step and wakes the body.
    pub fn set_constant_torque(&mut self, torque: Vec3) {
        self.constant_torque = torque;
        self.wake();
    }

    /// Returns the torque applied every step.
    pub fn constant_torque(&self) -> Vec3 {
        self.constant_torque
    }

    /// Returns the index of the island the body belongs to.
    pub fn island(&self) -> u32 {
        self.island
    }

    /// Returns the velocity measure used to decide when the body may sleep.
    pub fn sleep_velocity(&self) -> f32 {
        self.sleep_velocity
    }

    /// Includes or excludes the body from simulation. A change invalidates the
    /// shapes the world holds proxies for and is reported to the change log.
    pub fn set_simulated(&mut self, simulated: bool) {
        if self.simulated == simulated {
            return;
        }
        self.simulated = simulated;
        self.shape_generation = self.shape_generation.wrapping_add(1);
        self.notify();
    }

    /// Returns whether the body takes part in simulation.
    pub fn simulated(&self) -> bool {
        self.simulated
    }

    /// Enables or disables continuous collision detection for the body.
    pub fn set_bullet(&mut self, bullet: bool) {
        self.bullet = bullet;
    }

    /// Returns whether continuous collision detection is enabled.
    pub fn bullet(&self) -> bool {
        self.bullet
    }

    /// Marks the body as debris or not. Debris collides with static bodies and
    /// with bodies that are not debris, but never with other debris, so a cloud
    /// of small pieces costs no piece against piece contacts. A change drops the body's contacts and
    /// wakes it.
    pub fn set_debris(&mut self, debris: bool) {
        if self.debris == debris {
            return;
        }
        self.debris = debris;
        self.shape_generation = self.shape_generation.wrapping_add(1);
        self.wake();
    }

    /// Returns whether the body is debris.
    pub fn debris(&self) -> bool {
        self.debris
    }

    /// Allows or forbids sleeping; forbidding wakes the body.
    pub fn set_can_sleep(&mut self, can_sleep: bool) {
        self.can_sleep = can_sleep;
        if !can_sleep {
            self.wake();
        }
    }

    /// Returns whether the body may fall asleep.
    pub fn can_sleep(&self) -> bool {
        self.can_sleep
    }

    /// Puts the body to sleep, zeroing its velocities, or wakes it.
    pub fn set_sleeping(&mut self, sleeping: bool) {
        if sleeping {
            self.sleeping = true;
            self.linear_velocity = Vec3::ZERO;
            self.angular_velocity = Vec3::ZERO;
            self.notify();
        } else {
            self.wake();
        }
    }

    /// Returns whether the body is asleep.
    pub fn sleeping(&self) -> bool {
        self.sleeping
    }

    /// Associates the body with a voxel grid.
    pub fn set_voxel_grid(&mut self, grid: voxel_slot::Handle) {
        self.voxel_grid = grid;
    }

    /// Returns the associated voxel grid.
    pub fn voxel_grid(&self) -> voxel_slot::Handle {
        self.voxel_grid
    }

    /// Clears the sleep state and records the body as changed.
    fn wake(&mut self) {
        if self.sleeping {
            self.awake_time = 0.0;
        }
        self.sleeping = false;
        self.sleep_time = 0.0;
        self.notify();
    }

    /// Appends the body's slot to the change log once until it is consumed.
    fn notify(&mut self) {
        if let Some(log) = &self.change_log
            && !self.logged
        {
            self.logged = true;
            log.push(self.slot);
        }
    }
}
