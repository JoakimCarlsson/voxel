//! The realization of an authored document into a scene: its entities, in
//! document order, with their groups and components, and the prefab instances
//! it nests, each realized under its own entity.
//!
//! The documents, the component adapters and the scene stay with the host. The
//! walk decides the order in which the host is asked to create entities and
//! components, how parents are found among the entities already created, how
//! deeply prefabs may nest, which components are behaviours, and what is undone
//! when something fails: every entity the walk created is destroyed, the latest
//! first.

use voxel_math::Transform;
use voxel_slot::Handle;

/// Deepest nesting of prefab instances that realization follows.
const MAX_INSTANCE_DEPTH: usize = 32;

/// A globally unique identifier as its two words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Guid {
    /// The high word.
    pub high: u64,
    /// The low word.
    pub low: u64,
}

impl Guid {
    /// Whether the identifier names anything.
    pub const fn is_valid(self) -> bool {
        self.high != 0 || self.low != 0
    }
}

/// How the host realizes a component of an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// The component is authored disabled, so it is not realized.
    Disabled,
    /// The component type is not registered.
    Unavailable,
    /// The type has no adapter, so a behaviour implements it.
    Behaviour,
    /// The type has an adapter that creates it.
    Adapter,
}

/// A component of an entity record.
#[derive(Clone, Debug)]
pub struct ComponentInfo {
    /// The component type name.
    pub kind: String,
    /// How it is realized.
    pub class: Class,
    /// Whether it is a camera.
    pub camera: bool,
    /// Whether it asks to be the current camera.
    pub current: bool,
}

/// An entity record with its overrides applied.
#[derive(Clone, Debug)]
pub struct EntityInfo {
    /// The record's identifier.
    pub id: Guid,
    /// The record's parent, or none.
    pub parent: Guid,
    /// The record's name; empty for none.
    pub name: String,
    /// The transform relative to the parent.
    pub transform: Transform,
    /// Whether the entity starts active.
    pub active: bool,
    /// The groups it joins.
    pub groups: Vec<String>,
    /// The components it has.
    pub components: Vec<ComponentInfo>,
}

/// A prefab instance with the overrides of the enclosing instance applied.
#[derive(Clone, Debug)]
pub struct InstanceInfo {
    /// The host's index of the instance.
    pub index: u32,
    /// The instance's identifier.
    pub id: Guid,
    /// The instance's parent, or none.
    pub parent: Guid,
    /// The instance's name; empty for none.
    pub name: String,
    /// The transform relative to the parent.
    pub transform: Transform,
    /// Whether the instance starts active.
    pub active: bool,
}

/// How a new entity starts.
#[derive(Clone, Debug)]
pub struct EntityConfig {
    /// The name.
    pub name: String,
    /// The transform relative to the parent.
    pub transform: Transform,
    /// The parent, or none.
    pub parent: Handle,
    /// Whether the entity starts active.
    pub active: bool,
}

/// What a realization is asked to build.
#[derive(Clone, Debug)]
pub struct Config {
    /// The name of the root entity.
    pub name: String,
    /// The transform of the root entity.
    pub transform: Transform,
    /// The entity the top-level records are parented to.
    pub parent: Handle,
    /// Whether a root entity is created for the document.
    pub create_root: bool,
    /// Whether a camera that asks for it becomes the current camera.
    pub activate_camera: bool,
}

/// Why a realization stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abort {
    /// A host step failed and the host keeps the failure.
    Host,
    /// Prefab instances nest deeper than the limit.
    TooDeep,
}

/// The actions a realization asks of whoever owns the documents and the scene.
pub trait Host {
    /// The identifiers of the entity nodes of a document, in document order.
    fn entity_nodes(&mut self, document: u32) -> Vec<Guid>;
    /// The effective record of an entity of a document; the host keeps it for
    /// the component calls that follow.
    fn entity(&mut self, document: u32, instance: Option<u32>, id: Guid) -> EntityInfo;
    /// Whether the document has a prefab instance with the identifier.
    fn has_instance(&mut self, document: u32, id: Guid) -> bool;
    /// How many prefab instances a document has.
    fn instance_count(&mut self, document: u32) -> u32;
    /// The prefab instance at a position of a document, with the overrides of
    /// the enclosing instance applied; the host keeps it.
    fn instance(&mut self, document: u32, enclosing: Option<u32>, position: u32) -> InstanceInfo;
    /// Loads the prefab a kept instance names; returns its document.
    fn prefab(&mut self, instance: u32) -> Result<u32, Abort>;
    /// Creates an entity in the scene.
    fn create_entity(&mut self, config: &EntityConfig) -> Result<Handle, Abort>;
    /// Adds an entity to a group.
    fn add_group(&mut self, entity: Handle, group: &str) -> Result<(), Abort>;
    /// Creates a component of the kept entity record through its adapter.
    fn create_component(&mut self, entity: Handle, index: u32) -> Result<(), Abort>;
    /// The camera of an entity, invalid when it has none.
    fn find_camera(&mut self, entity: Handle) -> Handle;
    /// Whether the scene's current camera is live.
    fn has_current_camera(&mut self) -> bool;
    /// Makes a camera the scene's current camera.
    fn set_current_camera(&mut self, camera: Handle) -> Result<(), Abort>;
    /// Whether an entity is live.
    fn has_entity(&mut self, entity: Handle) -> bool;
    /// Destroys an entity with its children and components.
    fn destroy_entity(&mut self, entity: Handle) -> Result<(), Abort>;
    /// Records a realized entity.
    fn push_entity(&mut self, path: &[Guid], id: Guid, handle: Handle);
    /// Records a component implemented by a behaviour.
    fn push_behavior(&mut self, path: &[Guid], id: Guid, handle: Handle, index: u32);
    /// Records a realized camera.
    fn push_camera(&mut self, camera: Handle);
    /// Records a diagnostic.
    fn push_diagnostic(&mut self, text: &str);
    /// Records the root entity.
    fn set_root(&mut self, root: Handle);
    /// Applies the settings of the scene asset being realized to the scene: its
    /// environment, acoustics, physics and destruction.
    fn apply_settings(&mut self);
    /// The entity record the scene asset names as its starting camera, or none.
    fn starting_camera(&mut self) -> Guid;
}

/// An entity the walk made, with the prefab instances it is inside.
struct Made {
    /// The instances above the entity, outermost first.
    path: Vec<Guid>,
    /// The record's identifier.
    id: Guid,
    /// The entity.
    handle: Handle,
}

/// The state of one walk.
struct Walk<'a, H: Host> {
    /// The host.
    host: &'a mut H,
    /// Whether a camera that asks for it becomes the current camera.
    activate_camera: bool,
    /// The entities created, in creation order.
    created: Vec<Handle>,
    /// The entities realized, in the order they were recorded.
    made: Vec<Made>,
    /// The cameras realized.
    cameras: Vec<Handle>,
}

impl<H: Host> Walk<'_, H> {
    /// Creates an entity and remembers it for cleanup.
    fn create(&mut self, config: &EntityConfig) -> Result<Handle, Abort> {
        let handle = self.host.create_entity(config)?;
        self.created.push(handle);
        Ok(handle)
    }

    /// Records a realized entity with the host and the walk.
    fn record(&mut self, path: &[Guid], id: Guid, handle: Handle) {
        self.host.push_entity(path, id, handle);
        self.made.push(Made {
            path: path.to_vec(),
            id,
            handle,
        });
    }

    /// Creates the enabled components of a record on its entity. Unavailable
    /// types add a diagnostic, and types with no adapter are collected as
    /// behaviours.
    fn components(
        &mut self,
        info: &EntityInfo,
        handle: Handle,
        path: &[Guid],
    ) -> Result<(), Abort> {
        for (position, component) in info.components.iter().enumerate() {
            let index = u32::try_from(position).unwrap_or(u32::MAX);
            match component.class {
                Class::Disabled => continue,
                Class::Unavailable => {
                    self.host.push_diagnostic(&format!(
                        "component type {} on {} is unavailable",
                        component.kind, info.name
                    ));
                    continue;
                }
                Class::Behaviour => {
                    self.host.push_behavior(path, info.id, handle, index);
                    continue;
                }
                Class::Adapter => {}
            }
            self.host.create_component(handle, index)?;
            if component.camera {
                let camera = self.host.find_camera(handle);
                if camera.is_valid() {
                    self.cameras.push(camera);
                    self.host.push_camera(camera);
                    if self.activate_camera && component.current {
                        self.host.set_current_camera(camera)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The entity a record's parent names among the entities of this document,
    /// the latest that matches, or the root.
    fn parent_of(known: &[(Guid, Handle)], parent: Guid, root: Handle) -> Handle {
        known
            .iter()
            .rev()
            .find(|(id, _)| *id == parent)
            .map_or(root, |(_, handle)| *handle)
    }

    /// Realizes the entities and nested prefab instances of a document under a
    /// root.
    fn build(
        &mut self,
        document: u32,
        root: Handle,
        path: &[Guid],
        instance: Option<u32>,
        depth: usize,
    ) -> Result<(), Abort> {
        if depth > MAX_INSTANCE_DEPTH {
            return Err(Abort::TooDeep);
        }
        let mut known: Vec<(Guid, Handle)> = Vec::new();
        for id in self.host.entity_nodes(document) {
            let info = self.host.entity(document, instance, id);
            let mut parent = Self::parent_of(&known, info.parent, root);
            if info.parent.is_valid()
                && parent == root
                && self.host.has_instance(document, info.parent)
                && let Some(entry) = self
                    .made
                    .iter()
                    .rev()
                    .find(|entry| entry.id == info.parent && entry.path == path)
            {
                parent = entry.handle;
            }
            let config = EntityConfig {
                name: if info.name.is_empty() {
                    "Entity".to_owned()
                } else {
                    info.name.clone()
                },
                transform: info.transform,
                parent,
                active: info.active,
            };
            let handle = self.create(&config)?;
            known.push((info.id, handle));
            for group in &info.groups {
                self.host.add_group(handle, group)?;
            }
            self.record(path, info.id, handle);
            self.components(&info, handle, path)?;
        }
        for position in 0..self.host.instance_count(document) {
            let nested = self.host.instance(document, instance, position);
            let parent = Self::parent_of(&known, nested.parent, root);
            let config = EntityConfig {
                name: if nested.name.is_empty() {
                    "Prefab".to_owned()
                } else {
                    nested.name.clone()
                },
                transform: nested.transform,
                parent,
                active: nested.active,
            };
            let handle = self.create(&config)?;
            self.record(path, nested.id, handle);
            let prefab = self.host.prefab(nested.index)?;
            let mut child_path = path.to_vec();
            child_path.push(nested.id);
            self.build(prefab, handle, &child_path, Some(nested.index), depth + 1)?;
        }
        Ok(())
    }

    /// Destroys the entities the walk created, the latest first.
    fn undo(&mut self) -> Result<(), Abort> {
        while let Some(handle) = self.created.pop() {
            if self.host.has_entity(handle) {
                self.host.destroy_entity(handle)?;
            }
        }
        Ok(())
    }
}

/// What a realization built.
#[derive(Clone, Debug, Default)]
pub struct Built {
    /// The entities realized, with the instances above them.
    pub entities: Vec<(Vec<Guid>, Guid, Handle)>,
}

/// Realizes a document into the scene. A failure destroys everything the walk
/// created before it is reported.
pub fn realize_document<H: Host>(
    host: &mut H,
    document: u32,
    config: &Config,
) -> Result<Built, Abort> {
    let mut walk = Walk {
        host,
        activate_camera: config.activate_camera,
        created: Vec::new(),
        made: Vec::new(),
        cameras: Vec::new(),
    };
    let outcome = (|| {
        let mut root = config.parent;
        if config.create_root {
            root = walk.create(&EntityConfig {
                name: config.name.clone(),
                transform: config.transform,
                parent: config.parent,
                active: true,
            })?;
            walk.host.set_root(root);
        }
        walk.build(document, root, &[], None, 0)
    })();
    if let Err(abort) = outcome {
        walk.undo()?;
        return Err(abort);
    }
    if config.activate_camera
        && !walk.cameras.is_empty()
        && !walk.host.has_current_camera()
        && let Some(&first) = walk.cameras.first()
    {
        walk.host.set_current_camera(first)?;
    }
    Ok(Built {
        entities: walk
            .made
            .into_iter()
            .map(|entry| (entry.path, entry.id, entry.handle))
            .collect(),
    })
}

/// Realizes a scene asset: its settings are applied, its document realized with
/// the first camera that asks becoming the current one, and its starting camera,
/// when it names one, made current.
pub fn realize_scene<H: Host>(host: &mut H) -> Result<Built, Abort> {
    host.apply_settings();
    let config = Config {
        name: "Prefab".to_owned(),
        transform: Transform::IDENTITY,
        parent: Handle::default(),
        create_root: false,
        activate_camera: true,
    };
    let built = realize_document(host, 0, &config)?;
    let starting = host.starting_camera();
    if starting.is_valid() {
        let entity = built
            .entities
            .iter()
            .find(|(path, id, _)| path.is_empty() && *id == starting)
            .map_or_else(Handle::default, |(_, _, handle)| *handle);
        let camera = host.find_camera(entity);
        if camera.is_valid() {
            host.set_current_camera(camera)?;
        }
    }
    Ok(built)
}
