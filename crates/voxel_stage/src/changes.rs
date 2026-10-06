//! The log of structural changes a stage keeps: entities created, destroyed
//! and activated, components attached and removed, destruction queued and
//! voxel bodies split.

use voxel_scene::{Change, ComponentKind, ComponentRef, KINDS};
use voxel_slot::Handle;

use crate::stage::Stage;

/// What a logged change did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ChangeKind {
    /// An entity was created.
    EntityCreated = 0,
    /// A component was attached to an entity.
    ComponentAttached = 1,
    /// A component was removed from an entity.
    ComponentRemoved = 2,
    /// An entity was queued for destruction.
    EntityDestroyQueued = 3,
    /// An entity was destroyed.
    EntityDestroyed = 4,
    /// An entity's activity in the hierarchy changed.
    EntityActiveChanged = 5,
    /// A voxel body split off a piece or kept the rest.
    VoxelBodySplit = 6,
}

impl ChangeKind {
    /// The kind a log entry's number names.
    pub const fn from_raw(raw: u8) -> Option<Self> {
        Some(match raw {
            0 => Self::EntityCreated,
            1 => Self::ComponentAttached,
            2 => Self::ComponentRemoved,
            3 => Self::EntityDestroyQueued,
            4 => Self::EntityDestroyed,
            5 => Self::EntityActiveChanged,
            6 => Self::VoxelBodySplit,
            _ => return None,
        })
    }
}

/// The component a logged change concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangedComponent {
    /// The kind of the component.
    pub kind: ComponentKind,
    /// The handle of the component.
    pub handle: Handle,
}

/// One logged change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneChange {
    /// The number of the change, counting from one.
    pub sequence: u64,
    /// What changed.
    pub kind: ChangeKind,
    /// The entity concerned.
    pub entity: Handle,
    /// The second entity concerned, invalid for none.
    pub related: Handle,
    /// The component concerned, when there is one.
    pub component: Option<ChangedComponent>,
}

/// The component kinds in the order of their numbers.
const KINDS_BY_NUMBER: [ComponentKind; KINDS] = [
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

/// The component a log entry's reference names; none for no component.
fn changed_component(reference: &ComponentRef) -> Option<ChangedComponent> {
    let number = usize::from(reference.kind).checked_sub(1)?;
    let kind = *KINDS_BY_NUMBER.get(number)?;
    Some(ChangedComponent {
        kind,
        handle: Handle {
            index: reference.index,
            generation: reference.generation,
        },
    })
}

/// The typed form of a raw log entry; none when its kind is unknown.
fn scene_change(change: &Change) -> Option<SceneChange> {
    Some(SceneChange {
        sequence: change.sequence,
        kind: ChangeKind::from_raw(change.kind)?,
        entity: change.entity,
        related: change.related,
        component: changed_component(&change.component),
    })
}

impl Stage {
    /// Appends a numbered entry to the change log.
    pub(crate) fn record(
        &mut self,
        kind: ChangeKind,
        entity: Handle,
        related: Handle,
        component: Option<(ComponentKind, Handle)>,
    ) {
        let reference =
            component.map_or_else(ComponentRef::default, |(kind, handle)| ComponentRef {
                kind: kind as u8 + 1,
                index: handle.index,
                generation: handle.generation,
            });
        self.components
            .record(kind as u8, entity, related, reference);
    }

    /// Logs the attachment of a component to an entity.
    pub(crate) fn record_attached(&mut self, entity: Handle, kind: ComponentKind, handle: Handle) {
        self.record(
            ChangeKind::ComponentAttached,
            entity,
            Handle::default(),
            Some((kind, handle)),
        );
    }

    /// Logs the removal of a component from an entity.
    pub(crate) fn record_removed(&mut self, entity: Handle, kind: ComponentKind, handle: Handle) {
        self.record(
            ChangeKind::ComponentRemoved,
            entity,
            Handle::default(),
            Some((kind, handle)),
        );
    }

    /// The changes since the log was last cleared, oldest first.
    pub fn changes(&self) -> impl Iterator<Item = SceneChange> + '_ {
        self.components.changes().iter().filter_map(scene_change)
    }

    /// The number of the latest change, which keeps counting when the log is
    /// cleared.
    pub fn change_sequence(&self) -> u64 {
        self.components.sequence()
    }

    /// Empties the change log.
    pub fn clear_changes(&mut self) {
        self.components.clear_changes();
    }
}
