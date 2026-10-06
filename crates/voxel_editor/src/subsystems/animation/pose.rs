//! Poses as the timeline reads and writes them: rotation and scale out of a
//! basis, and the stage seam the preview is posed through.

use std::f32::consts::PI;

use voxel_document::{EntityRecord, Guid};
use voxel_math::{Quat, Transform, Vec3};
use voxel_slot::Handle;
use voxel_stage::{Preview, Stage, basis_from_rotation_scale, basis_rotation, basis_scale};

use super::preview::PoseStage;
use super::state::NodePose;

/// The roll, pitch and yaw of a rotation in degrees, as the editor shows it.
pub fn euler_degrees(rotation: Quat) -> Vec3 {
    let basis = rotation.to_basis();
    let pitch = (-basis.x.z).clamp(-1.0, 1.0).asin();
    let roll = basis.y.z.atan2(basis.z.z);
    let yaw = basis.x.y.atan2(basis.x.x);
    let degrees = 180.0_f32 / PI;
    Vec3::new(roll * degrees, pitch * degrees, yaw * degrees)
}

/// The rotation of a roll, pitch and yaw in degrees.
pub fn rotation_from_euler_degrees(euler: Vec3) -> Quat {
    let radians = PI / 180.0_f32;
    let around_x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), euler.x * radians);
    let around_y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), euler.y * radians);
    let around_z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), euler.z * radians);
    (around_z * around_y * around_x).normalize()
}

/// The pose a key is taken from for a node of a document.
pub fn node_pose(entities: &[EntityRecord], node: Guid) -> Option<NodePose> {
    let record = entities.iter().find(|entity| entity.id == node)?;
    Some(NodePose {
        origin: record.transform.origin,
        rotation: basis_rotation(&record.transform.basis),
        scale: basis_scale(&record.transform.basis),
        active: record.active,
    })
}

/// The stage the preview is posed on, with the preview that maps its entities
/// to document nodes.
pub struct StagePose<'a> {
    /// The live scene.
    pub stage: &'a mut Stage,
    /// The realization of the current document.
    pub preview: &'a Preview,
}

impl PoseStage for StagePose<'_> {
    type Entity = Handle;

    /// Whether the stage holds the entity.
    fn has_entity(&self, entity: Handle) -> bool {
        self.stage.has_entity(entity)
    }

    /// The entity at a path below an owner.
    fn find_entity(&self, owner: Handle, path: &str) -> Option<Handle> {
        self.stage.find_entity(owner, path).ok()
    }

    /// The local transform of the entity split into origin, rotation and scale.
    fn local_pose(&self, entity: Handle) -> (Vec3, Quat, Vec3) {
        let transform = self
            .stage
            .entity(entity)
            .map_or(Transform::IDENTITY, |found| found.transform);
        (
            transform.origin,
            basis_rotation(&transform.basis),
            basis_scale(&transform.basis),
        )
    }

    /// Sets the local transform of the entity.
    fn set_local_pose(&mut self, entity: Handle, origin: Vec3, rotation: Quat, scale: Vec3) {
        let _ = self.stage.set_entity_transform(
            entity,
            Transform {
                basis: basis_from_rotation_scale(rotation, scale),
                origin,
            },
        );
    }

    /// Sets whether the entity is active.
    fn set_active(&mut self, entity: Handle, active: bool) {
        let _ = self.stage.set_entity_active(entity, active);
    }

    /// The document node of the entity.
    fn node_for(&self, entity: Handle) -> Option<Guid> {
        self.preview.node_for(entity)
    }
}
