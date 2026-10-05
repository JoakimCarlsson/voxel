//! The stage: the entities of the preview scene and the components attached to
//! them.

use voxel_grid::{Dims, Grid};
use voxel_math::{Aabb, Transform, Vec3};
use voxel_particles::{EmitterHandle, ParticleWorld};
use voxel_render::frame::{LightKind, Weather, WorldVolume};
use voxel_scene::{BodyKind, CameraSource, ComponentKind, Components, Config, Entity, World};
use voxel_slot::{Handle, SlotMap};

use crate::camera::Camera;
use crate::environment::SceneEnvironment;
use crate::error::StageError;
use crate::light::Light;
use crate::particles::GridCollider;
use crate::records::{
    AnimationPlayerRecord, AudioListenerRecord, AudioSourceRecord, AudioZoneRecord, Body,
    GridEntry, VoxelBodyConfig, default_palette,
};
use crate::ui::StageUi;

/// The live scene the editor previews.
///
/// Physics, audio and animation components are data only: nothing steps a
/// body, sounds a source or plays a clip. Particles are live.
pub struct Stage {
    /// The entity hierarchy.
    pub(crate) world: World,
    /// Which components each entity has.
    pub(crate) components: Components,
    /// The cameras.
    pub(crate) cameras: SlotMap<Camera>,
    /// The lights by kind: directional, point, spot.
    pub(crate) lights: [SlotMap<Light>; 3],
    /// The voxel grids.
    pub(crate) grids: SlotMap<GridEntry>,
    /// The voxel bodies.
    pub(crate) bodies: SlotMap<Body>,
    /// The audio sources.
    pub(crate) audio_sources: SlotMap<AudioSourceRecord>,
    /// The audio listeners.
    pub(crate) audio_listeners: SlotMap<AudioListenerRecord>,
    /// The audio zones.
    pub(crate) audio_zones: SlotMap<AudioZoneRecord>,
    /// The animation players.
    pub(crate) animation_players: SlotMap<AnimationPlayerRecord>,
    /// The particle effects and emitters.
    pub(crate) particles: ParticleWorld,
    /// The interface controls.
    pub(crate) ui: StageUi,
    /// The camera frames are rendered with.
    pub(crate) current_camera: Handle,
    /// The sky, post effects and fog.
    pub(crate) environment: SceneEnvironment,
    /// The wind, surface weather and lightning.
    pub(crate) weather: Weather,
    /// Where the voxel world volume sits.
    pub(crate) world_volume: WorldVolume,
    /// The particles of the latest frame.
    pub(crate) frame_particles: Vec<voxel_render::frame::Particle>,
}

impl Default for Stage {
    /// An empty stage.
    fn default() -> Self {
        Self::new()
    }
}

/// The index of a light kind in the light stores.
pub(crate) const fn light_slot(kind: LightKind) -> usize {
    match kind {
        LightKind::Directional => 0,
        LightKind::Point => 1,
        LightKind::Spot => 2,
    }
}

/// The component kind of a light kind.
const fn light_component(kind: LightKind) -> ComponentKind {
    match kind {
        LightKind::Directional => ComponentKind::DirectionalLight,
        LightKind::Point => ComponentKind::PointLight,
        LightKind::Spot => ComponentKind::SpotLight,
    }
}

/// The handle of an emitter as the stage's component table keeps it.
pub(crate) const fn plain(handle: EmitterHandle) -> Handle {
    Handle {
        index: handle.index,
        generation: handle.generation,
    }
}

/// The emitter a stage handle names.
pub(crate) const fn tagged(handle: Handle) -> EmitterHandle {
    EmitterHandle::new(handle.index, handle.generation)
}

impl Stage {
    /// Creates an empty stage.
    pub fn new() -> Self {
        Self {
            world: World::new(),
            components: Components::new(),
            cameras: SlotMap::default(),
            lights: [SlotMap::default(), SlotMap::default(), SlotMap::default()],
            grids: SlotMap::default(),
            bodies: SlotMap::default(),
            audio_sources: SlotMap::default(),
            audio_listeners: SlotMap::default(),
            audio_zones: SlotMap::default(),
            animation_players: SlotMap::default(),
            particles: ParticleWorld::new(),
            ui: StageUi::default(),
            current_camera: Handle::default(),
            environment: SceneEnvironment::default(),
            weather: Weather::default(),
            world_volume: WorldVolume::default(),
            frame_particles: Vec::new(),
        }
    }

    /// The entity world.
    pub const fn world(&self) -> &World {
        &self.world
    }

    /// The environment.
    pub const fn environment(&self) -> &SceneEnvironment {
        &self.environment
    }

    /// The environment, mutably.
    pub const fn environment_mut(&mut self) -> &mut SceneEnvironment {
        &mut self.environment
    }

    /// The weather.
    pub const fn weather(&self) -> &Weather {
        &self.weather
    }

    /// The weather, mutably.
    pub const fn weather_mut(&mut self) -> &mut Weather {
        &mut self.weather
    }

    /// The world volume.
    pub const fn world_volume(&self) -> &WorldVolume {
        &self.world_volume
    }

    /// The world volume, mutably.
    pub const fn world_volume_mut(&mut self) -> &mut WorldVolume {
        &mut self.world_volume
    }

    /// The particle world.
    pub const fn particles(&self) -> &ParticleWorld {
        &self.particles
    }

    /// The particle world, mutably.
    pub const fn particles_mut(&mut self) -> &mut ParticleWorld {
        &mut self.particles
    }

    /// Creates an entity and settles the activity of what it joins.
    ///
    /// # Errors
    ///
    /// When the name is empty or the parent is not live.
    pub fn create_entity(&mut self, config: Config) -> Result<Handle, StageError> {
        let handle = self.world.create(config)?;
        self.components.add_entity(handle);
        self.apply_activity();
        Ok(handle)
    }

    /// Whether an entity is live.
    pub fn has_entity(&self, entity: Handle) -> bool {
        self.world.contains(entity)
    }

    /// An entity.
    pub fn entity(&self, entity: Handle) -> Option<&Entity> {
        self.world.get(entity)
    }

    /// The live entities.
    pub fn entities(&self) -> &[Handle] {
        self.world.handles()
    }

    /// The global transform of an entity; the identity for one that is not
    /// live.
    pub fn entity_global_transform(&mut self, entity: Handle) -> Transform {
        self.world.resolve_global(entity)
    }

    /// Names an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or the name is empty.
    pub fn set_entity_name(&mut self, entity: Handle, name: &str) -> Result<(), StageError> {
        Ok(self.world.set_name(entity, name.to_owned())?)
    }

    /// Sets the local transform of an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn set_entity_transform(
        &mut self,
        entity: Handle,
        transform: Transform,
    ) -> Result<(), StageError> {
        Ok(self.world.set_transform(entity, transform)?)
    }

    /// Sets the transform of an entity so that its global transform is the
    /// given one.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn set_entity_global_transform(
        &mut self,
        entity: Handle,
        global: Transform,
    ) -> Result<(), StageError> {
        self.world.set_global_transform(entity, global)?;
        Ok(())
    }

    /// Moves an entity under a parent.
    ///
    /// # Errors
    ///
    /// When the parent is invalid or the move would make a cycle.
    pub fn reparent_entity(
        &mut self,
        entity: Handle,
        parent: Handle,
        keep_global: bool,
    ) -> Result<(), StageError> {
        self.world.reparent(entity, parent, keep_global)?;
        self.apply_activity();
        Ok(())
    }

    /// Sets whether an entity is active.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn set_entity_active(&mut self, entity: Handle, active: bool) -> Result<(), StageError> {
        self.world.set_active(entity, active)?;
        self.apply_activity();
        Ok(())
    }

    /// Adds an entity to a group.
    ///
    /// # Errors
    ///
    /// When the entity is not live or the group name is empty.
    pub fn add_entity_to_group(&mut self, entity: Handle, group: &str) -> Result<(), StageError> {
        Ok(self.world.join_group(entity, group)?)
    }

    /// Finds an entity below a root by a slash separated path of names.
    ///
    /// # Errors
    ///
    /// When the root is not live.
    pub fn find_entity(&self, root: Handle, path: &str) -> Result<Handle, StageError> {
        Ok(self.world.find(root, path)?)
    }

    /// Whether an entity and all its ancestors are active.
    pub fn is_active_in_hierarchy(&self, entity: Handle) -> bool {
        self.world
            .get(entity)
            .is_some_and(|value| value.active_in_hierarchy)
    }

    /// Applies the activity changes of the entity world to the components that
    /// follow them: emitters are suspended while their entity is inactive.
    pub(crate) fn apply_activity(&mut self) {
        for effect in self.world.take_effects() {
            self.apply_active(effect.entity, effect.active);
        }
        drop(self.world.take_touched());
    }

    /// Applies the activity of an entity to its components.
    fn apply_active(&mut self, entity: Handle, active: bool) {
        if let Some(handle) = self.find(entity, ComponentKind::ParticleEmitter)
            && let Some(emitter) = self.particles.emitter_mut(tagged(handle))
        {
            emitter.set_suspended(!active);
        }
    }

    /// The component of a kind an entity has.
    pub(crate) fn find(&self, entity: Handle, kind: ComponentKind) -> Option<Handle> {
        self.components
            .get(entity, kind)
            .filter(|handle| handle.is_valid())
    }

    /// Fails when the entity cannot take a component of the kind.
    fn require_free(
        &self,
        entity: Handle,
        kind: ComponentKind,
        what: &str,
    ) -> Result<(), StageError> {
        if !self.world.contains(entity) {
            return Err(StageError::from(voxel_scene::Error::NotLive));
        }
        if self.find(entity, kind).is_some() {
            return Err(StageError::new(format!("Entity already has {what}")));
        }
        Ok(())
    }

    /// Records a new component with its entity.
    fn register(&mut self, entity: Handle, kind: ComponentKind, handle: Handle) {
        self.components.set(entity, kind, handle);
        self.components.set_owner(kind, handle, entity);
    }

    /// Forgets a destroyed component.
    fn unregister(&mut self, kind: ComponentKind, handle: Handle) {
        let owner = self.components.owner(kind, handle);
        self.components.clear_owner(kind, handle);
        self.components.clear_if(owner, kind, handle);
    }

    /// The entity that owns a component; invalid when it is unknown.
    pub fn component_entity(&self, kind: ComponentKind, handle: Handle) -> Handle {
        self.components.owner(kind, handle)
    }

    /// Writes the global transform of an entity to its components.
    pub(crate) fn write_consumers(&mut self, entity: Handle, global: Transform) {
        if let Some(handle) = self.find(entity, ComponentKind::Camera)
            && let Some(camera) = self.cameras.get_mut(handle)
        {
            camera.transform = global;
        }
        for kind in [LightKind::Directional, LightKind::Point, LightKind::Spot] {
            if let Some(handle) = self.find(entity, light_component(kind))
                && let Some(light) = self.lights[light_slot(kind)].get_mut(handle)
            {
                light.transform = global;
            }
        }
        if let Some(handle) = self.find(entity, ComponentKind::VoxelGrid)
            && let Some(entry) = self.grids.get_mut(handle)
        {
            entry.grid.set_transform(&global);
        }
        if let Some(handle) = self.find(entity, ComponentKind::AudioSource)
            && let Some(record) = self.audio_sources.get_mut(handle)
        {
            record.transform = global;
        }
        if let Some(handle) = self.find(entity, ComponentKind::AudioListener)
            && let Some(record) = self.audio_listeners.get_mut(handle)
        {
            record.transform = global;
        }
        if let Some(handle) = self.find(entity, ComponentKind::AudioZone)
            && let Some(record) = self.audio_zones.get_mut(handle)
        {
            record.transform = global;
        }
        if let Some(handle) = self.find(entity, ComponentKind::ParticleEmitter)
            && let Some(emitter) = self.particles.emitter_mut(tagged(handle))
        {
            emitter.set_transform(global);
        }
    }

    /// Writes the global transforms of everything that changed to the
    /// components. Run it before reading any transform of a component.
    pub fn resolve_transforms(&mut self) {
        for resolved in self.world.resolve_transforms() {
            self.write_consumers(resolved.entity, resolved.global);
        }
    }

    /// Destroys an entity with its children and components.
    ///
    /// # Errors
    ///
    /// When the entity is not live.
    pub fn destroy_entity(&mut self, entity: Handle) -> Result<(), StageError> {
        let children = self
            .world
            .get(entity)
            .ok_or_else(|| StageError::from(voxel_scene::Error::NotLive))?
            .children
            .clone();
        for child in children {
            self.destroy_entity(child)?;
        }
        if let Some(all) = self.components.all(entity) {
            for (index, handle) in all.into_iter().enumerate() {
                if handle.is_valid() {
                    self.destroy_component_at(index, handle);
                }
            }
        }
        self.ui.detach(entity);
        self.components.remove_entity(entity);
        self.world.remove(entity)?;
        self.apply_activity();
        Ok(())
    }

    /// Destroys the component of a kind index.
    fn destroy_component_at(&mut self, index: usize, handle: Handle) {
        const ORDER: [ComponentKind; voxel_scene::KINDS] = [
            ComponentKind::Camera,
            ComponentKind::VoxelGrid,
            ComponentKind::VoxelBody,
            ComponentKind::DirectionalLight,
            ComponentKind::PointLight,
            ComponentKind::SpotLight,
            ComponentKind::RigidBody,
            ComponentKind::StaticBody,
            ComponentKind::AudioSource,
            ComponentKind::AudioListener,
            ComponentKind::AudioZone,
            ComponentKind::AnimationPlayer,
            ComponentKind::ParticleEmitter,
        ];
        if let Some(kind) = ORDER.get(index) {
            self.destroy_component(*kind, handle);
        }
    }

    /// Destroys a component of any kind; kinds the stage has no store for are
    /// ignored.
    pub fn destroy_component(&mut self, kind: ComponentKind, handle: Handle) {
        match kind {
            ComponentKind::Camera => {
                self.cameras.remove(handle);
                if self.current_camera == handle {
                    self.current_camera = Handle::default();
                }
            }
            ComponentKind::VoxelGrid => {
                let owner = self.components.owner(kind, handle);
                let body = self.find(owner, ComponentKind::VoxelBody);
                if let Some(body) = body
                    && self
                        .bodies
                        .get(body)
                        .is_some_and(|value| value.grid == handle)
                {
                    self.destroy_component(ComponentKind::VoxelBody, body);
                    return;
                }
                self.grids.remove(handle);
            }
            ComponentKind::VoxelBody => {
                if let Some(body) = self.bodies.remove(handle) {
                    self.unregister(ComponentKind::VoxelGrid, body.grid);
                    self.grids.remove(body.grid);
                }
            }
            ComponentKind::DirectionalLight => {
                self.lights[0].remove(handle);
            }
            ComponentKind::PointLight => {
                self.lights[1].remove(handle);
            }
            ComponentKind::SpotLight => {
                self.lights[2].remove(handle);
            }
            ComponentKind::AudioSource => {
                self.audio_sources.remove(handle);
            }
            ComponentKind::AudioListener => {
                self.audio_listeners.remove(handle);
            }
            ComponentKind::AudioZone => {
                self.audio_zones.remove(handle);
            }
            ComponentKind::AnimationPlayer => {
                self.animation_players.remove(handle);
            }
            ComponentKind::ParticleEmitter => self.particles.destroy_emitter(tagged(handle)),
            ComponentKind::RigidBody | ComponentKind::StaticBody => return,
        }
        self.unregister(kind, handle);
    }

    /// Creates a camera on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a camera.
    pub fn create_camera_on(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::Camera, "a camera")?;
        let transform = self.entity_global_transform(entity);
        let mut camera = Camera::default();
        camera.transform = transform;
        let handle = self.cameras.insert(camera);
        self.register(entity, ComponentKind::Camera, handle);
        Ok(handle)
    }

    /// Creates a camera on a new entity named after it.
    ///
    /// # Errors
    ///
    /// Never in practice; the new entity is always valid.
    pub fn create_camera(&mut self) -> Result<Handle, StageError> {
        let name = format!("Camera{}", self.components.next_name());
        let entity = self.create_entity(Config {
            name,
            transform: Transform::IDENTITY,
            parent: Handle::default(),
            active: true,
        })?;
        self.create_camera_on(entity)
    }

    /// A camera.
    pub fn camera(&self, handle: Handle) -> Option<&Camera> {
        self.cameras.get(handle)
    }

    /// A camera, mutably. Its transform is overwritten when its entity moves.
    pub fn camera_mut(&mut self, handle: Handle) -> Option<&mut Camera> {
        self.cameras.get_mut(handle)
    }

    /// The camera of an entity.
    pub fn find_camera(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::Camera)
    }

    /// The cameras.
    pub fn cameras(&self) -> &[Handle] {
        self.cameras.handles()
    }

    /// Makes a camera the one frames are rendered with.
    ///
    /// # Errors
    ///
    /// When the camera is not live.
    pub fn set_current_camera(&mut self, camera: Handle) -> Result<(), StageError> {
        if !self.cameras.contains(camera) {
            return Err(StageError::new("Handle does not refer to a live camera"));
        }
        self.current_camera = camera;
        Ok(())
    }

    /// The current camera, when it is live.
    pub fn current_camera(&self) -> Option<Handle> {
        Some(self.current_camera).filter(|handle| self.cameras.contains(*handle))
    }

    /// The current camera as a source for rays and projection, when its entity
    /// is active.
    pub fn current_camera_source(&mut self) -> Option<CameraSource> {
        self.resolve_transforms();
        let handle = self.current_camera()?;
        let owner = self.components.owner(ComponentKind::Camera, handle);
        if !self.is_active_in_hierarchy(owner) {
            return None;
        }
        self.cameras.get(handle).map(Camera::source)
    }

    /// Creates a light on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a light of the kind.
    pub fn create_light(&mut self, kind: LightKind, entity: Handle) -> Result<Handle, StageError> {
        let component = light_component(kind);
        self.require_free(entity, component, "a light of this kind")?;
        let mut light = Light::new(kind);
        light.transform = self.entity_global_transform(entity);
        let handle = self.lights[light_slot(kind)].insert(light);
        self.register(entity, component, handle);
        Ok(handle)
    }

    /// A light.
    pub fn light(&self, kind: LightKind, handle: Handle) -> Option<&Light> {
        self.lights[light_slot(kind)].get(handle)
    }

    /// A light, mutably.
    pub fn light_mut(&mut self, kind: LightKind, handle: Handle) -> Option<&mut Light> {
        self.lights[light_slot(kind)].get_mut(handle)
    }

    /// The light of a kind an entity has.
    pub fn find_light(&self, kind: LightKind, entity: Handle) -> Option<Handle> {
        self.find(entity, light_component(kind))
    }

    /// The lights of a kind.
    pub fn lights(&self, kind: LightKind) -> &[Handle] {
        self.lights[light_slot(kind)].handles()
    }

    /// Creates a voxel grid on an entity from a grid.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel grid.
    pub fn create_voxel_grid(
        &mut self,
        entity: Handle,
        mut grid: Grid,
    ) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::VoxelGrid, "a voxel grid")?;
        let transform = self.entity_global_transform(entity);
        grid.set_transform(&transform);
        let handle = self.grids.insert(GridEntry::new(grid));
        self.register(entity, ComponentKind::VoxelGrid, handle);
        Ok(handle)
    }

    /// Creates an empty voxel grid of the default palette on a new entity at an
    /// origin.
    ///
    /// # Errors
    ///
    /// When the extent is outside what a grid holds.
    pub fn create_voxel_grid_at(&mut self, dims: Dims, origin: Vec3) -> Result<Handle, StageError> {
        let grid = Grid::new(dims, Vec3::ZERO, &default_palette())
            .map_err(|error| StageError::new(format!("cannot create a voxel grid: {error:?}")))?;
        let name = format!("VoxelGrid{}", self.components.next_name());
        let entity = self.create_entity(Config {
            name,
            transform: Transform::new(voxel_math::Basis::IDENTITY, origin),
            parent: Handle::default(),
            active: true,
        })?;
        self.create_voxel_grid(entity, grid)
    }

    /// A voxel grid.
    pub fn voxel_grid(&self, handle: Handle) -> Option<&Grid> {
        self.grids.get(handle).map(|entry| &entry.grid)
    }

    /// A voxel grid, mutably.
    pub fn voxel_grid_mut(&mut self, handle: Handle) -> Option<&mut Grid> {
        self.grids.get_mut(handle).map(|entry| &mut entry.grid)
    }

    /// The voxel grid of an entity.
    pub fn find_voxel_grid(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::VoxelGrid)
    }

    /// The voxel grids.
    pub fn voxel_grids(&self) -> &[Handle] {
        self.grids.handles()
    }

    /// Creates a voxel body and its grid on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel body or a voxel grid, or the
    /// extent is outside what a grid holds.
    pub fn create_voxel_body(
        &mut self,
        entity: Handle,
        config: VoxelBodyConfig,
    ) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::VoxelBody, "a voxel body")?;
        self.require_free(entity, ComponentKind::VoxelGrid, "a voxel grid")?;
        let grid = Grid::new(config.dims, Vec3::ZERO, &default_palette())
            .map_err(|error| StageError::new(format!("cannot create a voxel grid: {error:?}")))?;
        let grid = self.create_voxel_grid(entity, grid)?;
        let body = self.bodies.insert(Body {
            kind: config.kind,
            anchor_below: config.anchor_below,
            grid,
        });
        self.register(entity, ComponentKind::VoxelBody, body);
        Ok(body)
    }

    /// A voxel body.
    pub fn voxel_body(&self, handle: Handle) -> Option<&Body> {
        self.bodies.get(handle)
    }

    /// The voxel body of an entity.
    pub fn find_voxel_body(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::VoxelBody)
    }

    /// The voxel bodies.
    pub fn voxel_bodies(&self) -> &[Handle] {
        self.bodies.handles()
    }

    /// The grid of a voxel body.
    pub fn voxel_body_grid(&self, body: Handle) -> Option<Handle> {
        self.bodies.get(body).map(|value| value.grid)
    }

    /// How a voxel body would move.
    pub fn voxel_body_kind(&self, body: Handle) -> Option<BodyKind> {
        self.bodies.get(body).map(|value| value.kind)
    }

    /// Turns the voxel grid of an entity into the grid of a voxel body,
    /// keeping its voxels and palette.
    ///
    /// # Errors
    ///
    /// When the entity is not live or the grid cannot be rebuilt.
    pub fn attach_voxel_body(
        &mut self,
        entity: Handle,
        kind: BodyKind,
        anchor_below: i32,
    ) -> Result<(), StageError> {
        if self.find_voxel_body(entity).is_some() {
            return Ok(());
        }
        let existing = self
            .find_voxel_grid(entity)
            .ok_or_else(|| StageError::new("Entity has no voxel grid"))?;
        let source = self
            .voxel_grid(existing)
            .cloned()
            .ok_or_else(|| StageError::new("Entity has no voxel grid"))?;
        self.destroy_component(ComponentKind::VoxelGrid, existing);
        let body = self.create_voxel_body(
            entity,
            VoxelBodyConfig {
                dims: source.dims(),
                kind,
                anchor_below,
            },
        )?;
        let grid = self
            .voxel_body_grid(body)
            .and_then(|handle| self.voxel_grid_mut(handle))
            .ok_or_else(|| StageError::new("Voxel body has no grid"))?;
        grid.set_palette(source.palette())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        grid.set_cells(source.cells())
            .map_err(|error| StageError::new(format!("{error:?}")))
    }

    /// Turns the voxel body of an entity back into a plain voxel grid, keeping
    /// its voxels and palette.
    ///
    /// # Errors
    ///
    /// When the grid cannot be rebuilt.
    pub fn detach_voxel_body(&mut self, entity: Handle) -> Result<(), StageError> {
        let Some(body) = self.find_voxel_body(entity) else {
            return Ok(());
        };
        let source = self
            .voxel_body_grid(body)
            .and_then(|handle| self.voxel_grid(handle))
            .cloned()
            .ok_or_else(|| StageError::new("Voxel body has no grid"))?;
        self.destroy_component(ComponentKind::VoxelBody, body);
        let mut grid = Grid::new(source.dims(), Vec3::ZERO, source.palette())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        grid.set_cells(source.cells())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        self.create_voxel_grid(entity, grid)?;
        Ok(())
    }

    /// Creates an audio source record on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_source(
        &mut self,
        entity: Handle,
        record: AudioSourceRecord,
    ) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioSource, "an audio source")?;
        let handle = self.audio_sources.insert(record);
        self.register(entity, ComponentKind::AudioSource, handle);
        Ok(handle)
    }

    /// Creates an audio listener record on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_listener(
        &mut self,
        entity: Handle,
        record: AudioListenerRecord,
    ) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioListener, "an audio listener")?;
        let handle = self.audio_listeners.insert(record);
        self.register(entity, ComponentKind::AudioListener, handle);
        Ok(handle)
    }

    /// Creates an audio zone record on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_zone(
        &mut self,
        entity: Handle,
        record: AudioZoneRecord,
    ) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioZone, "an audio zone")?;
        let handle = self.audio_zones.insert(record);
        self.register(entity, ComponentKind::AudioZone, handle);
        Ok(handle)
    }

    /// Creates an animation player record on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_animation_player(
        &mut self,
        entity: Handle,
        record: AnimationPlayerRecord,
    ) -> Result<Handle, StageError> {
        self.require_free(
            entity,
            ComponentKind::AnimationPlayer,
            "an animation player",
        )?;
        let handle = self.animation_players.insert(record);
        self.register(entity, ComponentKind::AnimationPlayer, handle);
        Ok(handle)
    }

    /// The audio source of an entity.
    pub fn audio_source(&self, entity: Handle) -> Option<&AudioSourceRecord> {
        self.find(entity, ComponentKind::AudioSource)
            .and_then(|handle| self.audio_sources.get(handle))
    }

    /// The audio listener of an entity.
    pub fn audio_listener(&self, entity: Handle) -> Option<&AudioListenerRecord> {
        self.find(entity, ComponentKind::AudioListener)
            .and_then(|handle| self.audio_listeners.get(handle))
    }

    /// The audio zone of an entity.
    pub fn audio_zone(&self, entity: Handle) -> Option<&AudioZoneRecord> {
        self.find(entity, ComponentKind::AudioZone)
            .and_then(|handle| self.audio_zones.get(handle))
    }

    /// The animation player of an entity.
    pub fn animation_player(&self, entity: Handle) -> Option<&AnimationPlayerRecord> {
        self.find(entity, ComponentKind::AnimationPlayer)
            .and_then(|handle| self.animation_players.get(handle))
    }

    /// Creates a particle emitter on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_particle_emitter(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::ParticleEmitter, "a particle emitter")?;
        let transform = self.entity_global_transform(entity);
        let emitter = self.particles.create_emitter();
        let handle = plain(emitter);
        if let Some(value) = self.particles.emitter_mut(emitter) {
            value.set_transform(transform);
        }
        self.register(entity, ComponentKind::ParticleEmitter, handle);
        let active = self.is_active_in_hierarchy(entity);
        self.apply_active(entity, active);
        Ok(handle)
    }

    /// The particle emitter of an entity.
    pub fn find_particle_emitter(&self, entity: Handle) -> Option<EmitterHandle> {
        self.find(entity, ComponentKind::ParticleEmitter)
            .map(tagged)
    }

    /// The live emitter of an entity.
    pub fn particle_emitter(&self, entity: Handle) -> Option<&voxel_particles::Emitter> {
        let handle = self.find_particle_emitter(entity)?;
        self.particles.emitter(handle)
    }

    /// The live emitter of an entity, mutable.
    pub fn particle_emitter_mut(
        &mut self,
        entity: Handle,
    ) -> Option<&mut voxel_particles::Emitter> {
        let handle = self.find_particle_emitter(entity)?;
        self.particles.emitter_mut(handle)
    }

    /// Restarts every emitter playing an effect asset.
    pub fn restart_particle_previews(&mut self, effect: voxel_document::Guid) {
        let handle = self.particles.find_asset_effect(effect);
        if !handle.valid() {
            return;
        }
        for emitter in self.particles.emitters().to_vec() {
            if let Some(value) = self.particles.emitter_mut(emitter)
                && value.effect() == handle
            {
                value.restart();
            }
        }
    }

    /// Replaces the effect bound to an asset with a new version, loading the
    /// effect its sub emitter names from the library; emitters playing it
    /// follow the change.
    pub fn reload_particle_effect(
        &mut self,
        assets: &mut voxel_assets::AssetLibrary,
        asset: voxel_document::Guid,
        effect: &voxel_document::ParticleEffect,
    ) {
        crate::particles::reload_effect(&mut self.particles, assets, asset, effect);
    }

    /// The particles alive in the emitters playing an effect asset.
    pub fn alive_particles(&self, effect: voxel_document::Guid) -> u32 {
        let handle = self.particles.find_asset_effect(effect);
        if !handle.valid() {
            return 0;
        }
        self.particles
            .emitters()
            .iter()
            .filter_map(|emitter| self.particles.emitter(*emitter))
            .filter(|emitter| emitter.effect() == handle)
            .map(voxel_particles::Emitter::alive)
            .sum()
    }

    /// Steps the particles by a duration. Particles collide with the voxel
    /// grids of active entities and are blown by the weather's wind.
    pub fn advance_particles(&mut self, delta_seconds: f32) {
        self.resolve_transforms();
        let active: Vec<Handle> = self
            .grids
            .handles()
            .iter()
            .copied()
            .filter(|handle| {
                let owner = self.components.owner(ComponentKind::VoxelGrid, *handle);
                !owner.is_valid()
                    || !self.world.contains(owner)
                    || self.is_active_in_hierarchy(owner)
            })
            .collect();
        let mut collider = GridCollider::default();
        for handle in &active {
            if let Some(entry) = self.grids.get(*handle) {
                collider.add(&entry.grid);
            }
        }
        self.particles.set_wind(self.weather.wind);
        self.particles.advance(delta_seconds, Some(&collider), &[]);
    }

    /// The interface controls.
    pub const fn ui(&self) -> &StageUi {
        &self.ui
    }

    /// The interface controls, mutably.
    pub const fn ui_mut(&mut self) -> &mut StageUi {
        &mut self.ui
    }

    /// Makes the control of a component type for an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live, has a control, or the type is not one.
    pub fn attach_ui_node(
        &mut self,
        entity: Handle,
        component: &str,
    ) -> Result<voxel_ui::Handle, StageError> {
        if !self.world.contains(entity) {
            return Err(StageError::from(voxel_scene::Error::NotLive));
        }
        self.ui.attach(entity, component)
    }

    /// The control an entity realizes.
    pub fn find_ui_node(&self, entity: Handle) -> Option<voxel_ui::Handle> {
        self.ui.node_of(entity)
    }

    /// Destroys the control of an entity.
    pub fn detach_ui_node(&mut self, entity: Handle) {
        self.ui.detach(entity);
    }

    /// Parents each control under the control of its nearest ancestor entity.
    pub fn resolve_ui_hierarchy(&mut self) {
        let world = &self.world;
        let parent_of = |entity: Handle| {
            world
                .get(entity)
                .map_or(Handle::default(), |value| value.parent)
        };
        self.ui.resolve_hierarchy(parent_of);
    }

    /// The world box of a voxel grid.
    pub fn voxel_grid_bounds(&mut self, handle: Handle) -> Option<Aabb> {
        self.resolve_transforms();
        let entry = self.grids.get(handle)?;
        let dims = entry.grid.dims();
        let size = voxel_grid::VOXEL_SIZE_METERS;
        let extent = Vec3::new(
            dims.x as f32 * size,
            dims.y as f32 * size,
            dims.z as f32 * size,
        );
        let transform = entry.grid.transform();
        let mut bounds: Option<Aabb> = None;
        for corner in 0_u32..8 {
            let local = Vec3::new(
                if corner & 1 != 0 { extent.x } else { 0.0 },
                if corner & 2 != 0 { extent.y } else { 0.0 },
                if corner & 4 != 0 { extent.z } else { 0.0 },
            );
            let point = transform.transform_point(local);
            let single = Aabb::new(point, point);
            bounds = Some(bounds.map_or(single, |value| value.merge(&single)));
        }
        bounds
    }
}
