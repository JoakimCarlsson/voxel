//! The bookkeeping that ties a scene's components to its entities: which
//! components each entity has, which entity owns each component, the log of
//! structural changes, and the counter that names generated entities.
//!
//! The components themselves stay with their pools. Handles are generational,
//! so a stale handle never reads or clears what a newer one holds.

use voxel_math::{Quat, Transform, Vec3};
use voxel_slot::Handle;

/// The kinds of component an entity can hold one of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// A camera.
    Camera = 0,
    /// A voxel grid.
    VoxelGrid = 1,
    /// A voxel body.
    VoxelBody = 2,
    /// A directional light.
    DirectionalLight = 3,
    /// A point light.
    PointLight = 4,
    /// A spot light.
    SpotLight = 5,
    /// A rigid body.
    RigidBody = 6,
    /// A static body.
    StaticBody = 7,
    /// An audio source.
    AudioSource = 8,
    /// An audio listener.
    AudioListener = 9,
    /// An audio zone.
    AudioZone = 10,
    /// An animation player.
    AnimationPlayer = 11,
    /// A particle emitter.
    ParticleEmitter = 12,
}

/// How many kinds of component there are.
pub const KINDS: usize = 13;

/// A reference to a component of the change log; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComponentRef {
    /// The kind of the log entry's component, 0 for none.
    pub kind: u8,
    /// The slot of the component.
    pub index: u32,
    /// The generation of the component.
    pub generation: u32,
}

/// One structural change; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// The number of the change, counting from one.
    pub sequence: u64,
    /// What changed.
    pub kind: u8,
    /// The entity concerned.
    pub entity: Handle,
    /// The second entity concerned.
    pub related: Handle,
    /// The component concerned.
    pub component: ComponentRef,
}

/// The components of one entity.
#[derive(Clone, Copy, Default)]
struct Slot {
    /// The generation of the entity the slot tracks.
    generation: u32,
    /// The component of each kind, invalid for none.
    handles: [Handle; KINDS],
}

/// The owner of a component, tagged with the component's generation.
#[derive(Clone, Copy, Default)]
struct Owner {
    /// The generation of the component.
    generation: u32,
    /// The entity that owns it.
    entity: Handle,
}

/// The previous and current pose of a rigid body, tagged with the body's
/// generation.
#[derive(Clone, Copy)]
struct PoseEntry {
    /// The generation of the body.
    generation: u32,
    /// The pose before the latest step.
    previous: (Vec3, Quat),
    /// The pose after the latest step.
    current: (Vec3, Quat),
    /// Whether any pose was recorded.
    recorded: bool,
}

impl Default for PoseEntry {
    /// An entry with nothing recorded.
    fn default() -> Self {
        Self {
            generation: 0,
            previous: (Vec3::ZERO, Quat::IDENTITY),
            current: (Vec3::ZERO, Quat::IDENTITY),
            recorded: false,
        }
    }
}

/// The bookkeeping of a scene's components.
#[derive(Default)]
pub struct Components {
    /// The latest two poses of each rigid body by body index.
    poses: Vec<PoseEntry>,
    /// The components of each entity by entity index.
    slots: Vec<Slot>,
    /// The owner of each component by kind and component index.
    owners: [Vec<Owner>; KINDS],
    /// The changes since the log was last cleared.
    log: Vec<Change>,
    /// The number of the latest change.
    sequence: u64,
    /// Bumped when the log changes.
    revision: u64,
    /// The generated entities named so far.
    generated: u64,
    /// Bumped when the component an entity holds or the owner of a component
    /// is set to another value or cleared.
    links: u64,
}

impl Components {
    /// Creates empty bookkeeping.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts tracking an entity with no components, replacing any earlier one.
    pub fn add_entity(&mut self, entity: Handle) {
        let index = entity.index as usize;
        if self.slots.len() <= index {
            self.slots.resize(index + 1, Slot::default());
        }
        self.slots[index] = Slot {
            generation: entity.generation,
            handles: [Handle::default(); KINDS],
        };
        self.links += 1;
    }

    /// Stops tracking an entity; stale handles are ignored.
    pub fn remove_entity(&mut self, entity: Handle) {
        if self.is_tracked(entity) {
            self.slots[entity.index as usize] = Slot::default();
            self.links += 1;
        }
    }

    /// Whether the entity is tracked.
    pub fn is_tracked(&self, entity: Handle) -> bool {
        entity.is_valid()
            && self
                .slots
                .get(entity.index as usize)
                .is_some_and(|slot| slot.generation == entity.generation)
    }

    /// The component of a kind an entity has; none when the entity is not
    /// tracked.
    pub fn get(&self, entity: Handle, kind: Kind) -> Option<Handle> {
        if !self.is_tracked(entity) {
            return None;
        }
        self.slots
            .get(entity.index as usize)
            .map(|slot| slot.handles[kind as usize])
    }

    /// Sets the component of a kind an entity has; false when the entity is not
    /// tracked.
    pub fn set(&mut self, entity: Handle, kind: Kind, component: Handle) -> bool {
        if !self.is_tracked(entity) {
            return false;
        }
        if let Some(slot) = self.slots.get_mut(entity.index as usize)
            && slot.handles[kind as usize] != component
        {
            slot.handles[kind as usize] = component;
            self.links += 1;
        }
        true
    }

    /// Clears the component of a kind an entity has when it is the given one.
    pub fn clear_if(&mut self, entity: Handle, kind: Kind, component: Handle) {
        if self.get(entity, kind) == Some(component) {
            self.set(entity, kind, Handle::default());
        }
    }

    /// Every component of an entity; none when it is not tracked.
    pub fn all(&self, entity: Handle) -> Option<[Handle; KINDS]> {
        if !self.is_tracked(entity) {
            return None;
        }
        self.slots
            .get(entity.index as usize)
            .map(|slot| slot.handles)
    }

    /// Records the owner of a component.
    pub fn set_owner(&mut self, kind: Kind, component: Handle, owner: Handle) {
        let list = &mut self.owners[kind as usize];
        let index = component.index as usize;
        if list.len() <= index {
            list.resize(index + 1, Owner::default());
        }
        let entry = Owner {
            generation: component.generation,
            entity: owner,
        };
        if list[index].generation != entry.generation || list[index].entity != entry.entity {
            list[index] = entry;
            self.links += 1;
        }
    }

    /// Forgets the owner of a component; stale handles are ignored.
    pub fn clear_owner(&mut self, kind: Kind, component: Handle) {
        if let Some(entry) = self.owners[kind as usize].get_mut(component.index as usize)
            && entry.generation == component.generation
        {
            *entry = Owner::default();
            self.links += 1;
        }
    }

    /// The owner of a component; invalid when it is unknown.
    pub fn owner(&self, kind: Kind, component: Handle) -> Handle {
        if !component.is_valid() {
            return Handle::default();
        }
        self.owners[kind as usize]
            .get(component.index as usize)
            .filter(|entry| entry.generation == component.generation)
            .map_or_else(Handle::default, |entry| entry.entity)
    }

    /// Appends a numbered entry to the change log.
    pub fn record(&mut self, kind: u8, entity: Handle, related: Handle, component: ComponentRef) {
        self.sequence += 1;
        self.revision += 1;
        self.log.push(Change {
            sequence: self.sequence,
            kind,
            entity,
            related,
            component,
        });
    }

    /// The changes since the log was last cleared.
    pub fn changes(&self) -> &[Change] {
        &self.log
    }

    /// Empties the log; the numbering goes on.
    pub fn clear_changes(&mut self) {
        self.log.clear();
        self.revision += 1;
    }

    /// The number of the latest change.
    pub const fn sequence(&self) -> u64 {
        self.sequence
    }

    /// The revision of the log.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// A number that changes whenever the component an entity holds or the
    /// owner of a component is set to another value or cleared.
    pub const fn links(&self) -> u64 {
        self.links
    }

    /// The next number for naming a generated entity.
    pub fn next_name(&mut self) -> u64 {
        self.generated += 1;
        self.generated
    }
}

impl Components {
    /// Records the latest pose of a rigid body; the first record sets the
    /// previous pose equal to the current one. Returns whether the body moved:
    /// whether its two latest poses now differ.
    pub fn record_pose(&mut self, body: Handle, position: Vec3, rotation: Quat) -> bool {
        if !body.is_valid() {
            return false;
        }
        let index = body.index as usize;
        if self.poses.len() <= index {
            self.poses.resize(index + 1, PoseEntry::default());
        }
        let entry = &mut self.poses[index];
        if entry.generation != body.generation || !entry.recorded {
            *entry = PoseEntry {
                generation: body.generation,
                previous: (position, rotation),
                current: (position, rotation),
                recorded: true,
            };
            return false;
        }
        entry.previous = entry.current;
        entry.current = (position, rotation);
        entry.previous != entry.current
    }

    /// Whether the two latest poses of a rigid body differ, so that the pose
    /// between them depends on the fraction asked for; false when no pose is
    /// recorded.
    pub fn pose_moved(&self, body: Handle) -> bool {
        self.poses
            .get(body.index as usize)
            .filter(|entry| {
                body.is_valid() && entry.recorded && entry.generation == body.generation
            })
            .is_some_and(|entry| entry.previous != entry.current)
    }

    /// Forgets the poses of a rigid body; stale handles are ignored.
    pub fn clear_pose(&mut self, body: Handle) {
        if let Some(entry) = self.poses.get_mut(body.index as usize)
            && entry.recorded
            && entry.generation == body.generation
        {
            *entry = PoseEntry::default();
        }
    }

    /// The transform between the two latest poses of a rigid body at a fraction
    /// of the way from the previous one; none when no pose is recorded.
    pub fn interpolated_pose(&self, body: Handle, fraction: f32) -> Option<Transform> {
        let entry = self.poses.get(body.index as usize).filter(|entry| {
            body.is_valid() && entry.recorded && entry.generation == body.generation
        })?;
        let position = entry.previous.0.lerp(entry.current.0, fraction);
        let rotation = entry.previous.1.slerp(entry.current.1, fraction);
        Some(Transform::new(rotation.to_basis(), position))
    }
}
