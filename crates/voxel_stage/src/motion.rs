//! How simulated bodies move their entities: the pose of each rigid body
//! written back after a step, the recorded pose history that renders a smooth
//! path between steps, and the bodies that stir particles.

use voxel_math::{Transform, Vec3};
use voxel_particles::ParticleMover;
use voxel_scene::{BodyKind, ComponentKind};
use voxel_slot::Handle;

use crate::physics::{TransformStats, plain_rigid, rigid_of, static_of};
use crate::stage::Stage;

/// Squared speed below which a body no longer stirs particles.
const PARTICLE_MOVER_REST_SPEED_SQUARED: f32 = 0.05 * 0.05;

impl Stage {
    /// Writes the pose of an entity to the physics bodies it owns.
    pub(crate) fn write_body_poses(&mut self, entity: Handle, global: Transform) {
        if let Some(handle) = self.find(entity, ComponentKind::RigidBody)
            && self.sim.world.has_rigid_body(rigid_of(handle))
        {
            self.sim
                .world
                .rigid_body_mut(rigid_of(handle))
                .set_transform(&global);
        }
        if let Some(handle) = self.find(entity, ComponentKind::StaticBody)
            && self.sim.world.has_static_body(static_of(handle))
        {
            self.sim
                .world
                .static_body_mut(static_of(handle))
                .set_transform(&global);
        }
    }

    /// Writes the transforms of everything that changed to the components and
    /// physics bodies that follow them, without publishing the counters.
    pub(crate) fn sync_transforms(&mut self) {
        for resolved in self.world.resolve_transforms() {
            self.write_consumers(resolved.entity, resolved.global);
            self.write_body_poses(resolved.entity, resolved.global);
        }
    }

    /// Writes the transforms of everything that changed to the components and
    /// physics bodies that follow them and publishes the counters of the work.
    ///
    /// Run it before reading the transform of any component. A frame's last two
    /// calls are this and [`Stage::apply_transform_interpolation`].
    pub fn resolve_transforms(&mut self) {
        self.sync_transforms();
        let published = self.world.publish_stats();
        self.sim.transform_stats = TransformStats {
            dirty: published.dirty,
            invalidated: published.invalidated,
            resolved: published.resolved,
            synchronized: published.synchronized,
            interpolated: self.sim.transform_stats.interpolated,
        };
    }

    /// The work the transform cache did as of the latest resolve.
    pub const fn transform_stats(&self) -> &TransformStats {
        &self.sim.transform_stats
    }

    /// Writes the pose of every simulated rigid body to the entity that owns it
    /// and records it for interpolation. A body without an entity writes to its
    /// grid directly.
    pub(crate) fn apply_body_transforms(&mut self) {
        for handle in self.sim.world.ordered_rigid_bodies() {
            let (position, rotation, simulated, transform, grid) = {
                let body = self.sim.world.rigid_body(handle);
                (
                    body.position(),
                    body.rotation(),
                    body.simulated(),
                    *body.transform(),
                    body.voxel_grid(),
                )
            };
            let body = plain_rigid(handle);
            self.components.record_pose(body, position, rotation);
            if !simulated {
                continue;
            }
            let owner = self.components.owner(ComponentKind::RigidBody, body);
            if !self.world.contains(owner) {
                if let Some(entry) = self.grids.get_mut(grid) {
                    entry.grid.set_transform(&transform);
                }
                continue;
            }
            if let Ok((written, _)) = self.world.apply_body_pose(owner, transform) {
                for item in written {
                    self.write_consumers(item.entity, item.global);
                }
            }
        }
    }

    /// Writes a global transform and the derived transforms of its descendants
    /// to render and audio consumers only.
    fn write_render_subtree(&mut self, entity: Handle, global: Transform) {
        for item in self.world.render_subtree(entity, global) {
            self.write_consumers(item.entity, item.global);
        }
    }

    /// Rewrites the render consumers of rigid body owners with their resolved,
    /// non-interpolated transforms.
    fn restore_render_transforms(&mut self) {
        for handle in self.sim.world.ordered_rigid_bodies() {
            let owner = self
                .components
                .owner(ComponentKind::RigidBody, plain_rigid(handle));
            if self.world.contains(owner) {
                let global = self.world.resolve_global(owner);
                self.write_render_subtree(owner, global);
                continue;
            }
            let body = self.sim.world.rigid_body(handle);
            let (grid, transform) = (body.voxel_grid(), *body.transform());
            if let Some(entry) = self.grids.get_mut(grid) {
                entry.grid.set_transform(&transform);
            }
        }
    }

    /// Writes the render transforms of simulated rigid bodies interpolated
    /// between their last two poses by a fraction. It writes render consumers
    /// only: never an entity transform, a cached global or a physics body.
    /// When interpolation is off it only restores the resolved transforms once.
    pub fn apply_transform_interpolation(&mut self, alpha: f32) {
        self.sim.transform_stats.interpolated = 0;
        if !self.sim.interpolation {
            if self.sim.interpolation_applied {
                self.restore_render_transforms();
                self.sim.interpolation_applied = false;
            }
            return;
        }
        let fraction = alpha.clamp(0.0, 1.0);
        for handle in self.sim.world.ordered_rigid_bodies() {
            let body = self.sim.world.rigid_body(handle);
            if !body.simulated() {
                continue;
            }
            let grid = body.voxel_grid();
            let Some(pose) = self
                .components
                .interpolated_pose(plain_rigid(handle), fraction)
            else {
                continue;
            };
            let owner = self
                .components
                .owner(ComponentKind::RigidBody, plain_rigid(handle));
            if self.world.contains(owner) {
                self.write_render_subtree(owner, pose);
            } else if let Some(entry) = self.grids.get_mut(grid) {
                entry.grid.set_transform(&pose);
            } else {
                continue;
            }
            self.sim.transform_stats.interpolated += 1;
        }
        self.sim.interpolation_applied = true;
    }

    /// Turns the blending of rigid body poses between steps on or off.
    pub const fn set_transform_interpolation(&mut self, enabled: bool) {
        self.sim.interpolation = enabled;
    }

    /// Whether rigid body poses are blended between steps.
    pub const fn transform_interpolation(&self) -> bool {
        self.sim.interpolation
    }

    /// The moving voxel bodies as boxes that stir particles.
    pub(crate) fn particle_movers(&self) -> Vec<ParticleMover> {
        let mut movers = Vec::new();
        for &handle in self.sim.table.handles() {
            let Some(state) = self.sim.table.get(handle) else {
                continue;
            };
            let (linear, angular) =
                if let Some(body) = self.sim.world.find_rigid_body(rigid_of(state.rigid)) {
                    if !body.simulated() {
                        continue;
                    }
                    (body.linear_velocity(), body.angular_velocity())
                } else if let Some(body) = self
                    .sim
                    .world
                    .find_static_body(static_of(state.fixed))
                    .filter(|_| state.kind == BodyKind::Kinematic)
                {
                    (body.linear_velocity(), body.angular_velocity())
                } else {
                    (Vec3::ZERO, Vec3::ZERO)
                };
            if linear.dot(linear) < PARTICLE_MOVER_REST_SPEED_SQUARED
                && angular.dot(angular) < PARTICLE_MOVER_REST_SPEED_SQUARED
            {
                continue;
            }
            let Some(entry) = self.grids.get(state.grid) else {
                continue;
            };
            movers.push(grid_mover(&entry.grid, linear, angular));
        }
        movers
    }
}

/// The box a moving grid stirs particles with.
fn grid_mover(grid: &voxel_grid::Grid, linear: Vec3, angular: Vec3) -> ParticleMover {
    let dims = grid.dims();
    let size = voxel_grid::VOXEL_SIZE_METERS;
    let extent = Vec3::new(
        dims.x as f32 * size * 0.5,
        dims.y as f32 * size * 0.5,
        dims.z as f32 * size * 0.5,
    );
    let transform = grid.transform();
    let basis = &transform.basis;
    let determinant = basis.determinant();
    let (x, y, z) = (basis.x.length(), basis.y.length(), basis.z.length());
    let scale = if determinant < 0.0 {
        Vec3::new(-x, y, z)
    } else {
        Vec3::new(x, y, z)
    };
    ParticleMover {
        transform: Transform::new(transform.basis, transform.transform_point(extent)),
        half_extents: Vec3::new(extent.x * scale.x, extent.y * scale.y, extent.z * scale.z),
        velocity: linear,
        angular_velocity: angular,
    }
}
