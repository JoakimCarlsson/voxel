//! The parts of the scene interface that look up and tear down what an entity
//! has: groups, queued destruction, and the owner, existence and destruction of
//! cameras, lights, voxel grids and particle emitters.

use voxel_particles::EmitterHandle;
use voxel_render::frame::LightKind;
use voxel_scene::{ComponentKind, Config};
use voxel_slot::Handle;

use crate::camera::Camera;
use crate::changes::ChangeKind;
use crate::error::StageError;
use crate::stage::{Stage, light_component, light_slot, plain};

impl Stage {
    /// Creates a root entity named after a prefix and the next generated number.
    pub(crate) fn create_named_entity(&mut self, prefix: &str) -> Result<Handle, StageError> {
        let name = format!("{prefix}{}", self.components.next_name());
        self.create_entity(Config {
            name,
            transform: voxel_math::Transform::IDENTITY,
            parent: Handle::default(),
            active: true,
        })
    }

    /// Reapplies the activity of an entity in the hierarchy to its components.
    pub(crate) fn refresh_component_active(&mut self, entity: Handle) {
        if let Some(active) = self
            .world
            .get(entity)
            .map(|value| value.active_in_hierarchy)
        {
            self.apply_active(entity, active);
        }
    }

    /// Whether an entity itself is active, whatever its ancestors are.
    pub fn is_entity_active(&self, entity: Handle) -> bool {
        self.world.get(entity).is_some_and(|value| value.active)
    }

    /// Removes an entity from a group.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn remove_entity_from_group(
        &mut self,
        entity: Handle,
        group: &str,
    ) -> Result<(), StageError> {
        Ok(self.world.leave_group(entity, group)?)
    }

    /// Whether an entity is in a group.
    pub fn entity_in_group(&self, entity: Handle, group: &str) -> bool {
        self.world.get(entity).is_some_and(|value| {
            value
                .groups
                .binary_search_by(|name| name.as_str().cmp(group))
                .is_ok()
        })
    }

    /// The entities of a group in the order they joined.
    pub fn group_entities(&self, group: &str) -> &[Handle] {
        self.world.group_members(group)
    }

    /// The names of the groups that have members, sorted.
    pub fn group_names(&self) -> &[String] {
        self.world.group_names()
    }

    /// Queues an entity for destruction at the next flush of the queue. Queuing
    /// an entity twice queues it once.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn queue_destroy_entity(&mut self, entity: Handle) -> Result<(), StageError> {
        if self.world.queue_destroy(entity)? {
            self.record(
                ChangeKind::EntityDestroyQueued,
                entity,
                Handle::default(),
                None,
            );
        }
        Ok(())
    }

    /// Whether an entity waits to be destroyed.
    pub fn is_destroy_queued(&self, entity: Handle) -> bool {
        self.world.is_destroy_queued(entity)
    }

    /// The entities that wait to be destroyed, in the order they were queued.
    pub fn queued_destroy_entities(&self) -> &[Handle] {
        self.world.destroy_queue()
    }

    /// Clears the change log and destroys the queued entities that are still
    /// live. A destruction that fails does not stop the others; the first
    /// failure is reported.
    ///
    /// # Errors
    ///
    /// The first failure to destroy a queued entity.
    pub fn flush_destroy_queue(&mut self) -> Result<(), StageError> {
        self.components.clear_changes();
        let mut outcome = Ok(());
        for entity in self.world.take_destroy_queue() {
            if self.world.contains(entity)
                && let Err(error) = self.destroy_entity(entity)
                && outcome.is_ok()
            {
                outcome = Err(error);
            }
        }
        outcome
    }

    /// Whether a handle names a live camera.
    pub fn has_camera(&self, handle: Handle) -> bool {
        self.cameras.contains(handle)
    }

    /// The entity of a camera; invalid when it has none.
    pub fn camera_entity(&self, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(ComponentKind::Camera, handle))
    }

    /// Destroys a camera.
    pub fn destroy_camera(&mut self, handle: Handle) {
        self.destroy_component(ComponentKind::Camera, handle);
    }

    /// The current camera when its entity is active in the hierarchy, after
    /// resolving transforms.
    pub fn find_current_camera(&mut self) -> Option<&Camera> {
        self.sync_transforms();
        let handle = self.current_camera()?;
        let owner = self.components.owner(ComponentKind::Camera, handle);
        if !self.is_active_in_hierarchy(owner) {
            return None;
        }
        self.cameras.get(handle)
    }

    /// Creates a light of a kind on a new entity named after it.
    ///
    /// # Errors
    ///
    /// Never in practice; the new entity is always valid.
    pub fn create_light_on_new_entity(&mut self, kind: LightKind) -> Result<Handle, StageError> {
        let prefix = match kind {
            LightKind::Directional => "DirectionalLight",
            LightKind::Point => "PointLight",
            LightKind::Spot => "SpotLight",
        };
        let entity = self.create_named_entity(prefix)?;
        self.create_light(kind, entity)
    }

    /// Whether a handle names a live light of a kind.
    pub fn has_light(&self, kind: LightKind, handle: Handle) -> bool {
        self.lights[light_slot(kind)].contains(handle)
    }

    /// The entity of a light; invalid when it has none.
    pub fn light_entity(&self, kind: LightKind, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(light_component(kind), handle))
    }

    /// Destroys a light of a kind.
    pub fn destroy_light(&mut self, kind: LightKind, handle: Handle) {
        self.destroy_component(light_component(kind), handle);
    }

    /// Whether a handle names a live voxel grid.
    pub fn has_voxel_grid(&self, handle: Handle) -> bool {
        self.grids.contains(handle)
    }

    /// The entity of a voxel grid; invalid when it has none.
    pub fn voxel_grid_entity(&self, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(ComponentKind::VoxelGrid, handle))
    }

    /// Destroys a voxel grid; the grid of a voxel body takes the body with it.
    pub fn destroy_voxel_grid(&mut self, handle: Handle) {
        self.destroy_component(ComponentKind::VoxelGrid, handle);
    }

    /// The entity of a particle emitter; invalid when it has none.
    pub fn particle_emitter_entity(&self, handle: EmitterHandle) -> Handle {
        self.live_owner(
            self.components
                .owner(ComponentKind::ParticleEmitter, plain(handle)),
        )
    }

    /// Destroys a particle emitter.
    pub fn destroy_particle_emitter(&mut self, handle: EmitterHandle) {
        self.destroy_component(ComponentKind::ParticleEmitter, plain(handle));
    }

    /// The live particle emitters.
    pub fn particle_emitters(&self) -> &[EmitterHandle] {
        self.particles.emitters()
    }
}
