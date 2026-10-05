//! Bodies of box shapes that never respond to forces, optionally driven
//! kinematically.

use crate::body;
use crate::shape;
use crate::shape::Cuboid;
use voxel_math::{Quat, Transform, Vec3};

/// A body of box shapes that never responds to forces, optionally driven
/// kinematically.
#[derive(Clone, Debug)]
pub struct Static {
    /// Shapes in index order.
    pub(crate) shapes: Vec<Cuboid>,
    /// Current pose.
    pub(crate) transform: Transform,
    /// Orientation the basis of the pose is derived from.
    pub(crate) rotation: Quat,
    /// Position at the previous step.
    pub(crate) stepped_position: Vec3,
    /// Orientation at the previous step.
    pub(crate) stepped_rotation: Quat,
    /// Linear velocity derived from the last step.
    pub(crate) linear_velocity: Vec3,
    /// Angular velocity derived from the last step.
    pub(crate) angular_velocity: Vec3,
    /// Counter that increments whenever the shapes or pose change.
    pub(crate) shape_generation: u32,
    /// Whether the body takes part in simulation.
    pub(crate) simulated: bool,
    /// Whether pose changes between steps become velocities.
    pub(crate) kinematic: bool,
    /// Whether the next pose change is a teleport rather than a motion.
    pub(crate) teleport: bool,
}

impl Default for Static {
    /// Returns a simulated, non-kinematic body with no shapes at the origin.
    fn default() -> Self {
        Self {
            shapes: Vec::new(),
            transform: Transform::IDENTITY,
            rotation: Quat::IDENTITY,
            stepped_position: Vec3::ZERO,
            stepped_rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            shape_generation: 1,
            simulated: true,
            kinematic: false,
            teleport: false,
        }
    }
}

impl Static {
    /// Creates a body with no shapes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a box shape, raising its half extents to the minimum. Returns
    /// the index of the new shape.
    pub fn add_box(&mut self, shape: &Cuboid) -> shape::Index {
        self.shapes.push(shape::clamped(shape));
        self.shape_generation = self.shape_generation.wrapping_add(1);
        (self.shapes.len() - 1) as shape::Index
    }

    /// Removes a shape, shifting later shapes down.
    pub fn remove_shape(&mut self, index: shape::Index) -> Result<(), body::Error> {
        if index as usize >= self.shapes.len() {
            return Err(body::Error::ShapeIndexOutOfRange);
        }
        self.shapes.remove(index as usize);
        self.shape_generation = self.shape_generation.wrapping_add(1);
        Ok(())
    }

    /// Removes every shape.
    pub fn clear_shapes(&mut self) {
        self.shapes.clear();
        self.shape_generation = self.shape_generation.wrapping_add(1);
    }

    /// Returns the number of shapes.
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// Returns a shape by index.
    pub fn box_shape(&self, index: shape::Index) -> Result<&Cuboid, body::Error> {
        self.shapes
            .get(index as usize)
            .ok_or(body::Error::ShapeIndexOutOfRange)
    }

    /// Returns all shapes in index order.
    pub fn boxes(&self) -> &[Cuboid] {
        &self.shapes
    }

    /// Sets the pose, normalising the rotation through a quaternion. A pose
    /// change clears velocities unless a simulated kinematic body is being
    /// moved.
    pub fn set_transform(&mut self, transform: &Transform) {
        let rotation = Quat::from_basis(transform.basis);
        self.set_pose(
            Transform::new(rotation.to_basis(), transform.origin),
            rotation,
        );
    }

    /// Returns the current pose.
    pub fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the world position, keeping the rotation.
    pub fn set_position(&mut self, position: Vec3) {
        self.set_pose(
            Transform::new(self.transform.basis, position),
            self.rotation,
        );
    }

    /// Returns the world position.
    pub fn position(&self) -> Vec3 {
        self.transform.origin
    }

    /// Sets the rotation, normalising it and keeping the position.
    pub fn set_rotation(&mut self, rotation: Quat) {
        let normalized = rotation.normalize();
        self.set_pose(
            Transform::new(normalized.to_basis(), self.transform.origin),
            normalized,
        );
    }

    /// Returns the rotation.
    pub fn rotation(&self) -> Quat {
        self.rotation
    }

    /// Enables or disables simulation. A change resets velocities and teleports
    /// a kinematic body.
    pub fn set_simulated(&mut self, simulated: bool) {
        if self.simulated == simulated {
            return;
        }
        self.simulated = simulated;
        self.teleport = self.kinematic;
        self.reset_stepped_state();
        self.shape_generation = self.shape_generation.wrapping_add(1);
    }

    /// Reports whether the body takes part in simulation.
    pub fn simulated(&self) -> bool {
        self.simulated
    }

    /// Marks the body as kinematic, so pose changes between steps become
    /// velocities.
    pub fn set_kinematic(&mut self, kinematic: bool) {
        if self.kinematic == kinematic {
            return;
        }
        self.kinematic = kinematic;
        self.teleport = kinematic;
        self.reset_stepped_state();
        self.shape_generation = self.shape_generation.wrapping_add(1);
    }

    /// Reports whether the body is kinematic.
    pub fn kinematic(&self) -> bool {
        self.kinematic
    }

    /// Returns the linear velocity derived from the last step, in metres per
    /// second.
    pub fn linear_velocity(&self) -> Vec3 {
        self.linear_velocity
    }

    /// Returns the angular velocity derived from the last step, in radians per
    /// second.
    pub fn angular_velocity(&self) -> Vec3 {
        self.angular_velocity
    }

    /// Reports whether either velocity is nonzero.
    pub fn moving(&self) -> bool {
        self.linear_velocity != Vec3::ZERO || self.angular_velocity != Vec3::ZERO
    }

    /// Records the current pose as the stepped pose and zeroes both velocities.
    fn reset_stepped_state(&mut self) {
        self.stepped_position = self.transform.origin;
        self.stepped_rotation = self.rotation;
        self.linear_velocity = Vec3::ZERO;
        self.angular_velocity = Vec3::ZERO;
    }

    /// Stores the pose and, unless a simulated kinematic move, resets stepped
    /// state and velocities.
    fn set_pose(&mut self, transform: Transform, rotation: Quat) {
        self.transform = transform;
        self.rotation = rotation;
        if self.kinematic && self.simulated && !self.teleport {
            return;
        }
        self.reset_stepped_state();
        self.shape_generation = self.shape_generation.wrapping_add(1);
    }

    /// Derives velocities from the pose change since the previous step.
    /// `inverse_step_seconds` is the reciprocal of the step duration.
    pub(crate) fn advance_kinematic(&mut self, inverse_step_seconds: f32) {
        self.teleport = false;
        self.linear_velocity =
            (self.transform.origin - self.stepped_position) * inverse_step_seconds;
        let mut delta = self.rotation * self.stepped_rotation.conjugate();
        if delta.w < 0.0 {
            delta = Quat::new(-delta.x, -delta.y, -delta.z, -delta.w);
        }
        let axis = Vec3::new(delta.x, delta.y, delta.z);
        let sine = axis.length();
        self.angular_velocity = if sine > 0.0 {
            axis * (2.0 * sine.atan2(delta.w) / sine * inverse_step_seconds)
        } else {
            Vec3::ZERO
        };
        self.stepped_position = self.transform.origin;
        self.stepped_rotation = self.rotation;
    }
}
