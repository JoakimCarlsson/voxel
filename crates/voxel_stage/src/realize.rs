//! The realization of authored documents into the stage, and keeping the
//! realized entities in step with edits of their records.

use std::sync::Arc;

use voxel_audio::Environment as AudioEnvironment;
use voxel_document::{
    ComponentRecord, EntityAsset, EntityDocument, EntityReference, Guid, PrefabInstanceRecord,
    SceneAsset, SceneSettings, effective_entity, find_override,
};
use voxel_math::Transform;
use voxel_physics::settings::Settings as PhysicsConfig;
use voxel_scene::{
    Abort, Class, ComponentInfo, EntityConfig, EntityInfo, InstanceInfo, RealizeHost,
    Settings as DestructionSettings, realize_document as walk_document,
    realize_scene as walk_scene,
};
use voxel_slot::Handle;

use crate::adapters::{Context, Target, adapter_for};
use crate::error::StageError;
use crate::props::property_bool;
use crate::stage::Stage;

pub use voxel_scene::RealizeConfig;

/// A realization configuration with the defaults of the engine: a root
/// entity named "Prefab", and no camera made current.
pub fn default_config() -> RealizeConfig {
    RealizeConfig {
        name: "Prefab".to_owned(),
        transform: Transform::IDENTITY,
        parent: Handle::default(),
        create_root: true,
        activate_camera: false,
    }
}

/// An entity a realization made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealizedEntity {
    /// The prefab instances the entity is inside, outermost first.
    pub instances: Vec<Guid>,
    /// The record's identifier.
    pub entity: Guid,
    /// The entity of the stage.
    pub handle: Handle,
}

/// A component a behaviour implements, which the stage does not run.
#[derive(Clone, Debug, PartialEq)]
pub struct RealizedBehavior {
    /// The prefab instances the entity is inside, outermost first.
    pub instances: Vec<Guid>,
    /// The record's identifier.
    pub entity: Guid,
    /// The entity of the stage.
    pub handle: Handle,
    /// The component record.
    pub record: ComponentRecord,
}

/// What realizing a document made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Realization {
    /// The root entity; invalid when none was made.
    pub root: Handle,
    /// The entities in the order they were recorded.
    pub entities: Vec<RealizedEntity>,
    /// The components behaviours implement.
    pub behaviors: Vec<RealizedBehavior>,
    /// The cameras made.
    pub cameras: Vec<Handle>,
    /// Problems that did not stop the realization.
    pub diagnostics: Vec<String>,
}

impl Realization {
    /// The entity realized for an identifier below a chain of instances.
    pub fn realized_entity(&self, instances: &[Guid], entity: Guid) -> Option<Handle> {
        self.entities
            .iter()
            .find(|entry| entry.entity == entity && entry.instances == instances)
            .map(|entry| entry.handle)
    }

    /// The entity realized for a node of the top level document.
    pub fn entity_for(&self, node: Guid) -> Option<Handle> {
        self.realized_entity(&[], node)
    }

    /// The node of the top level document an entity belongs to: the entity's
    /// own record, or the outermost prefab instance it is inside.
    pub fn node_for(&self, entity: Handle) -> Option<Guid> {
        self.entities
            .iter()
            .find(|record| record.handle == entity)
            .map(|record| record.instances.first().copied().unwrap_or(record.entity))
    }

    /// The entity an entity reference names from inside a chain of instances.
    pub fn resolve_entity_reference(
        &self,
        context: &[Guid],
        reference: &EntityReference,
    ) -> Option<Handle> {
        let mut path = context.to_vec();
        path.extend_from_slice(&reference.instances);
        self.realized_entity(&path, reference.entity)
    }
}

/// Converts an identifier to the walk's form.
const fn to_walk(guid: Guid) -> voxel_scene::Guid {
    voxel_scene::Guid {
        high: guid.high,
        low: guid.low,
    }
}

/// Converts an identifier from the walk's form.
const fn from_walk(guid: voxel_scene::Guid) -> Guid {
    Guid {
        high: guid.high,
        low: guid.low,
    }
}

/// Converts a path of identifiers from the walk's form.
fn path_from_walk(path: &[voxel_scene::Guid]) -> Vec<Guid> {
    path.iter().copied().map(from_walk).collect()
}

/// A document a walk reads.
enum Source<'a> {
    /// The document the caller passed.
    Borrowed(&'a EntityDocument),
    /// A prefab loaded from the library.
    Shared(Arc<EntityAsset>),
}

impl Source<'_> {
    /// The document.
    fn document(&self) -> &EntityDocument {
        match self {
            Source::Borrowed(document) => document,
            Source::Shared(asset) => &asset.content,
        }
    }
}

/// The documents, adapters and stage a walk works on.
struct Host<'a, 'b> {
    /// The stage that receives the entities.
    stage: &'a mut Stage,
    /// The library and registry.
    context: &'a mut Context<'b>,
    /// The scene asset, when a scene is realized.
    asset: Option<&'a SceneAsset>,
    /// The documents, the first being the top level one.
    documents: Vec<Source<'a>>,
    /// The prefab instances read so far.
    instances: Vec<PrefabInstanceRecord>,
    /// The effective record the latest entity call kept.
    current: Option<voxel_document::EntityRecord>,
    /// What the walk made.
    out: Realization,
    /// Why the walk stopped, when a step failed.
    failure: Option<StageError>,
}

impl Host<'_, '_> {
    /// Keeps a failure and aborts.
    fn fail(&mut self, error: impl Into<StageError>) -> Abort {
        self.failure = Some(error.into());
        Abort::Host
    }

    /// How a component is realized.
    fn classify(&self, component: &ComponentRecord) -> Class {
        if !component.enabled {
            Class::Disabled
        } else if self.context.registry.find(&component.kind).is_none() {
            Class::Unavailable
        } else if adapter_for(self.context.registry, &component.kind).is_none() {
            Class::Behaviour
        } else {
            Class::Adapter
        }
    }
}

impl RealizeHost for Host<'_, '_> {
    /// The entity nodes of a document in document order.
    fn entity_nodes(&mut self, document: u32) -> Vec<voxel_scene::Guid> {
        let Some(source) = self.documents.get(document as usize) else {
            return Vec::new();
        };
        voxel_document::nodes::node_order(source.document())
            .into_iter()
            .filter(|node| node.kind == voxel_document::nodes::NodeKind::Entity)
            .map(|node| to_walk(node.id))
            .collect()
    }

    /// The effective record of an entity.
    fn entity(
        &mut self,
        document: u32,
        instance: Option<u32>,
        id: voxel_scene::Guid,
    ) -> EntityInfo {
        let id = from_walk(id);
        let source = self
            .documents
            .get(document as usize)
            .and_then(|source| source.document().find_entity(id))
            .cloned()
            .unwrap_or_default();
        let overrides = instance.and_then(|index| self.instances.get(index as usize));
        let record = effective_entity(&source, overrides);
        let components = record
            .components
            .iter()
            .map(|component| {
                let camera = component.kind == voxel_document::builtin_schema::CAMERA;
                ComponentInfo {
                    kind: component.kind.clone(),
                    class: self.classify(component),
                    camera,
                    current: camera && property_bool(component, "current", false),
                }
            })
            .collect();
        let info = EntityInfo {
            id: to_walk(record.id),
            parent: to_walk(record.parent),
            name: record.name.clone(),
            transform: record.transform,
            active: record.active,
            groups: record.groups.clone(),
            components,
        };
        self.current = Some(record);
        info
    }

    /// Whether a document has a prefab instance.
    fn has_instance(&mut self, document: u32, id: voxel_scene::Guid) -> bool {
        self.documents
            .get(document as usize)
            .is_some_and(|source| source.document().find_instance(from_walk(id)).is_some())
    }

    /// How many prefab instances a document has.
    fn instance_count(&mut self, document: u32) -> u32 {
        self.documents.get(document as usize).map_or(0, |source| {
            u32::try_from(source.document().instances.len()).unwrap_or(u32::MAX)
        })
    }

    /// A prefab instance with the enclosing instance's overrides applied.
    fn instance(&mut self, document: u32, enclosing: Option<u32>, position: u32) -> InstanceInfo {
        let source = self
            .documents
            .get(document as usize)
            .and_then(|source| source.document().instances.get(position as usize))
            .cloned()
            .unwrap_or_default();
        let mut nested = source.clone();
        if let Some(outer) = enclosing.and_then(|index| self.instances.get(index as usize)) {
            if let Some(value) = find_override(outer, source.id, Guid::NONE, "transform") {
                nested.transform = value.value.transform;
            }
            if let Some(value) = find_override(outer, source.id, Guid::NONE, "active") {
                nested.active = value.value.boolean;
            }
        }
        let info = InstanceInfo {
            index: u32::try_from(self.instances.len()).unwrap_or(u32::MAX),
            id: to_walk(nested.id),
            parent: to_walk(nested.parent),
            name: nested.name.clone(),
            transform: nested.transform,
            active: nested.active,
        };
        self.instances.push(nested);
        info
    }

    /// Loads the prefab of a kept instance.
    fn prefab(&mut self, instance: u32) -> Result<u32, Abort> {
        let Some(reference) = self
            .instances
            .get(instance as usize)
            .map(|record| record.prefab.clone())
        else {
            return Err(self.fail("no prefab instance is kept"));
        };
        match self.context.assets.prefab_of(&reference) {
            Ok(asset) => {
                self.documents.push(Source::Shared(asset));
                Ok(u32::try_from(self.documents.len() - 1).unwrap_or(u32::MAX))
            }
            Err(message) => Err(self.fail(message)),
        }
    }

    /// Creates an entity.
    fn create_entity(&mut self, config: &EntityConfig) -> Result<Handle, Abort> {
        self.stage
            .create_entity(voxel_scene::Config {
                name: config.name.clone(),
                transform: config.transform,
                parent: config.parent,
                active: config.active,
            })
            .map_err(|error| self.fail(error))
    }

    /// Adds an entity to a group.
    fn add_group(&mut self, entity: Handle, group: &str) -> Result<(), Abort> {
        self.stage
            .add_entity_to_group(entity, group)
            .map_err(|error| self.fail(error))
    }

    /// Creates a component of the kept record through its adapter.
    fn create_component(&mut self, entity: Handle, index: u32) -> Result<(), Abort> {
        let Some(owner) = self.current.as_ref() else {
            return Err(self.fail("no entity record is kept"));
        };
        let Some(record) = owner.components.get(index as usize) else {
            return Err(self.fail("the component is not in the kept record"));
        };
        let Some(adapter) = adapter_for(self.context.registry, &record.kind) else {
            return Err(self.fail("the component type has no adapter"));
        };
        let target = Target {
            entity,
            owner,
            record,
        };
        let outcome = adapter.create(self.stage, self.context, target);
        outcome.map_err(|error| self.fail(error))
    }

    /// The camera of an entity.
    fn find_camera(&mut self, entity: Handle) -> Handle {
        self.stage.find_camera(entity).unwrap_or_default()
    }

    /// Whether the stage has a current camera.
    fn has_current_camera(&mut self) -> bool {
        self.stage.current_camera().is_some()
    }

    /// Makes a camera current.
    fn set_current_camera(&mut self, camera: Handle) -> Result<(), Abort> {
        self.stage
            .set_current_camera(camera)
            .map_err(|error| self.fail(error))
    }

    /// Whether an entity is live.
    fn has_entity(&mut self, entity: Handle) -> bool {
        self.stage.has_entity(entity)
    }

    /// Destroys an entity.
    fn destroy_entity(&mut self, entity: Handle) -> Result<(), Abort> {
        self.stage
            .destroy_entity(entity)
            .map_err(|error| self.fail(error))
    }

    /// Records a realized entity.
    fn push_entity(&mut self, path: &[voxel_scene::Guid], id: voxel_scene::Guid, handle: Handle) {
        self.out.entities.push(RealizedEntity {
            instances: path_from_walk(path),
            entity: from_walk(id),
            handle,
        });
    }

    /// Records a component a behaviour implements.
    fn push_behavior(
        &mut self,
        path: &[voxel_scene::Guid],
        id: voxel_scene::Guid,
        handle: Handle,
        index: u32,
    ) {
        let record = self
            .current
            .as_ref()
            .and_then(|owner| owner.components.get(index as usize))
            .cloned();
        if let Some(record) = record {
            self.out.behaviors.push(RealizedBehavior {
                instances: path_from_walk(path),
                entity: from_walk(id),
                handle,
                record,
            });
        }
    }

    /// Records a realized camera.
    fn push_camera(&mut self, camera: Handle) {
        self.out.cameras.push(camera);
    }

    /// Records a diagnostic.
    fn push_diagnostic(&mut self, text: &str) {
        self.out.diagnostics.push(text.to_owned());
    }

    /// Records the root entity.
    fn set_root(&mut self, root: Handle) {
        self.out.root = root;
    }

    /// Applies the settings of the scene asset.
    fn apply_settings(&mut self) {
        if let Some(asset) = self.asset {
            self.stage.apply_scene_settings(&asset.settings);
        }
    }

    /// The starting camera the scene asset names.
    fn starting_camera(&mut self) -> voxel_scene::Guid {
        self.asset.map_or_else(voxel_scene::Guid::default, |asset| {
            to_walk(asset.settings.starting_camera)
        })
    }
}

impl Stage {
    /// Applies the settings a scene file carries: the environment, the acoustics
    /// outside every zone, the physics and the destruction. The physics keeps
    /// the worker thread count, the solver lane preference and the contact
    /// recycling switch the stage was set up with, which a scene does not name.
    pub fn apply_scene_settings(&mut self, settings: &SceneSettings) {
        self.environment.apply_settings(&settings.environment);
        let acoustics = &settings.acoustics;
        let audio = self.audio_mut();
        audio.set_default_environment(AudioEnvironment {
            reverb_send: acoustics.reverb_send,
            reverb_decay_seconds: acoustics.reverb_decay,
            reverb_damping: acoustics.reverb_damping,
            high_frequency_damping: acoustics.high_frequency_damping,
            ambient_gain: acoustics.ambient_gain,
        });
        audio.reset_environment();
        let current = *self.sim.world.settings();
        let physics = &settings.physics;
        self.sim.world.set_settings(&PhysicsConfig {
            gravity: physics.gravity,
            fixed_step_seconds: physics.fixed_step_seconds,
            substeps: physics.substeps,
            max_steps_per_frame: physics.max_steps_per_frame,
            contact_hertz: physics.contact_hertz,
            contact_damping_ratio: physics.contact_damping_ratio,
            contact_push_out_speed: physics.contact_push_out_speed,
            restitution_threshold: physics.restitution_threshold,
            linear_slop: physics.linear_slop,
            sleep_velocity_threshold: physics.sleep_velocity_threshold,
            sleep_angular_velocity_threshold: physics.sleep_angular_velocity_threshold,
            time_to_sleep: physics.time_to_sleep,
            sleeping_enabled: physics.sleeping_enabled,
            continuous_enabled: physics.continuous_enabled,
            contact_recycling_enabled: current.contact_recycling_enabled,
            worker_threads: current.worker_threads,
            simd_lanes: current.simd_lanes,
        });
        let destruction = &settings.destruction;
        self.sim.settings = DestructionSettings {
            enabled: destruction.enabled,
            minimum_impact_speed: destruction.minimum_impact_speed,
            stress_falloff_radius: destruction.stress_falloff_radius,
            maximum_damage_radius: destruction.maximum_damage_radius,
        };
    }
}

/// Reports why a walk stopped.
fn failure_of(host: &mut Host<'_, '_>, abort: Abort) -> StageError {
    host.failure.take().unwrap_or_else(|| match abort {
        Abort::TooDeep => StageError::new("prefab instances are nested too deeply"),
        Abort::Host => StageError::new("the realization failed"),
    })
}

/// Realizes a document into the stage. A failure leaves the stage as it was.
///
/// # Errors
///
/// The reason a step of the walk failed.
pub fn realize_document(
    stage: &mut Stage,
    context: &mut Context<'_>,
    document: &EntityDocument,
    config: &RealizeConfig,
) -> Result<Realization, StageError> {
    let mut host = Host {
        stage,
        context,
        asset: None,
        documents: vec![Source::Borrowed(document)],
        instances: Vec::new(),
        current: None,
        out: Realization::default(),
        failure: None,
    };
    match walk_document(&mut host, 0, config) {
        Ok(_) => Ok(host.out),
        Err(abort) => Err(failure_of(&mut host, abort)),
    }
}

/// Realizes a scene asset: its environment is applied, its document realized
/// without a root, and its starting camera made current.
///
/// # Errors
///
/// The reason a step of the walk failed.
pub fn realize_scene(
    stage: &mut Stage,
    context: &mut Context<'_>,
    asset: &SceneAsset,
) -> Result<Realization, StageError> {
    let mut host = Host {
        stage,
        context,
        asset: Some(asset),
        documents: vec![Source::Borrowed(&asset.content)],
        instances: Vec::new(),
        current: None,
        out: Realization::default(),
        failure: None,
    };
    match walk_scene(&mut host) {
        Ok(_) => Ok(host.out),
        Err(abort) => Err(failure_of(&mut host, abort)),
    }
}

/// Destroys what a realization made.
pub fn destroy_realization(stage: &mut Stage, realization: &Realization) {
    if realization.root.is_valid() && stage.has_entity(realization.root) {
        drop(stage.destroy_entity(realization.root));
        return;
    }
    for entry in &realization.entities {
        if entry.instances.is_empty() && stage.has_entity(entry.handle) {
            drop(stage.destroy_entity(entry.handle));
        }
    }
}

/// Brings the realized entity of a node of the top level document in step with
/// its record: its name, transform and activity, and its components through
/// their adapters, without rebuilding anything.
///
/// # Errors
///
/// The reason an adapter failed.
pub fn sync_node(
    stage: &mut Stage,
    context: &mut Context<'_>,
    realization: &Realization,
    document: &EntityDocument,
    node: Guid,
) -> Result<(), StageError> {
    let Some(entity) = realization
        .entity_for(node)
        .filter(|entity| stage.has_entity(*entity))
    else {
        return Ok(());
    };
    if let Some(instance) = document.find_instance(node) {
        stage.set_entity_transform(entity, instance.transform)?;
        let name = if instance.name.is_empty() {
            "Prefab"
        } else {
            &instance.name
        };
        stage.set_entity_name(entity, name)?;
        return stage.set_entity_active(entity, instance.active);
    }
    let Some(record) = document.find_entity(node) else {
        return Ok(());
    };
    stage.set_entity_transform(entity, record.transform)?;
    let name = if record.name.is_empty() {
        "Entity"
    } else {
        &record.name
    };
    stage.set_entity_name(entity, name)?;
    stage.set_entity_active(entity, record.active)?;
    for component in &record.components {
        let Some(adapter) = adapter_for(context.registry, &component.kind) else {
            continue;
        };
        adapter.apply(
            stage,
            context,
            Target {
                entity,
                owner: record,
                record: component,
            },
        )?;
    }
    Ok(())
}
