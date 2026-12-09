//! How simulated bodies move their entities: the pose of each rigid body
//! written back after a step, the recorded pose history that renders a smooth
//! path between steps, and the bodies that stir particles.

use std::mem;

use voxel_math::{Transform, Vec3};
use voxel_particles::ParticleMover;
use voxel_physics::body::RigidHandle;
use voxel_scene::{BodyKind, ComponentKind};
use voxel_slot::Handle;

use crate::physics::{TransformStats, plain_rigid, rigid_of, static_of};
use crate::stage::Stage;

/// Squared speed below which a body no longer stirs particles.
const PARTICLE_MOVER_REST_SPEED_SQUARED: f32 = 0.05 * 0.05;

/// Merges two lists of rigid bodies that are each in ascending index order
/// into one in that order, each body once, with whether it came from the
/// first list.
fn merge_by_index<'a>(
    first: &'a [RigidHandle],
    second: &'a [RigidHandle],
) -> impl Iterator<Item = (RigidHandle, bool)> + 'a {
    let (mut left, mut right) = (0, 0);
    std::iter::from_fn(move || {
        let next = match (first.get(left), second.get(right)) {
            (Some(&a), Some(&b)) if a == b => {
                left += 1;
                right += 1;
                (a, true)
            }
            (Some(&a), Some(&b)) if (a.index, a.generation) < (b.index, b.generation) => {
                left += 1;
                (a, true)
            }
            (Some(&a), None) => {
                left += 1;
                (a, true)
            }
            (_, Some(&b)) => {
                right += 1;
                (b, false)
            }
            (None, None) => return None,
        };
        Some(next)
    })
}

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

    /// Writes the pose of every simulated rigid body the step changed to the
    /// entity that owns it and records it for interpolation. A body without
    /// an entity writes to its grid directly.
    ///
    /// A body that neither the step nor an edit changed keeps the pose its
    /// entity already has, so only the changed bodies are visited, in index
    /// order, along with those that moved in the step before: their pose is
    /// recorded once more, which makes the two latest poses equal and lets
    /// the frames that follow draw them at rest.
    pub(crate) fn apply_body_transforms(&mut self) {
        let changed = self.sim.world.take_changed_bodies();
        let before = mem::take(&mut self.sim.moving);
        let mut visited = Vec::with_capacity(changed.len() + before.len());
        let mut moving = Vec::new();
        for (handle, is_changed) in merge_by_index(&changed, &before) {
            let Some(body) = self.sim.world.find_rigid_body(handle) else {
                continue;
            };
            let (position, rotation, simulated, transform, grid) = (
                body.position(),
                body.rotation(),
                body.simulated(),
                *body.transform(),
                body.voxel_grid(),
            );
            let body = plain_rigid(handle);
            if self.components.record_pose(body, position, rotation) {
                moving.push(handle);
            }
            visited.push(handle);
            if !simulated || !is_changed {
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
        self.sim.unsettled = if self.sim.interpolation {
            merge_by_index(&visited, &self.sim.unsettled)
                .map(|(handle, _)| handle)
                .collect()
        } else {
            moving.clone()
        };
        self.sim.moving = moving;
        self.sim.stepped = visited;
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
    ///
    /// Only the bodies a step moved are written, and each for one frame more
    /// after it has stopped, which draws it where it rests; a body at rest
    /// keeps the transforms it has.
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
        let mut unsettled = mem::take(&mut self.sim.unsettled);
        unsettled.retain(|&handle| {
            let Some(body) = self.sim.world.find_rigid_body(handle) else {
                return false;
            };
            if !body.simulated() {
                return false;
            }
            let grid = body.voxel_grid();
            let Some(pose) = self
                .components
                .interpolated_pose(plain_rigid(handle), fraction)
            else {
                return false;
            };
            let owner = self
                .components
                .owner(ComponentKind::RigidBody, plain_rigid(handle));
            if self.world.contains(owner) {
                self.write_render_subtree(owner, pose);
            } else if let Some(entry) = self.grids.get_mut(grid) {
                entry.grid.set_transform(&pose);
            } else {
                return false;
            }
            self.sim.transform_stats.interpolated += 1;
            self.components.pose_moved(plain_rigid(handle))
        });
        self.sim.unsettled = unsettled;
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

    /// The moving voxel bodies as boxes that stir particles, and whether each
    /// grid, by its index, is that of a debris body.
    ///
    /// The crumbs of a blast are left out of the boxes: thousands of them
    /// are in the air at once, each a few cells across, and what one of them
    /// does to a puff of smoke is not seen. The caller leaves their grids
    /// out of what the particles collide with for the same reason.
    pub(crate) fn particle_movers(&self) -> (Vec<ParticleMover>, Vec<bool>) {
        let mut movers = Vec::new();
        let mut crumbs: Vec<bool> = Vec::new();
        for &handle in self.sim.table.handles() {
            let Some(state) = self.sim.table.get(handle) else {
                continue;
            };
            let (linear, angular) =
                if let Some(body) = self.sim.world.find_rigid_body(rigid_of(state.rigid)) {
                    if body.debris() {
                        let index = state.grid.index as usize;
                        if crumbs.len() <= index {
                            crumbs.resize(index + 1, false);
                        }
                        crumbs[index] = true;
                        continue;
                    }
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
        (movers, crumbs)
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
