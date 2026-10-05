//! The behaviours in execution order and their lifecycle state.

use voxel_diagnostic::names;

use crate::Handle;

/// Names one behaviour for as long as it lives. Ids grow with execution order,
/// so the behaviours added later always have the larger ids.
pub type SlotId = u64;

/// The events a behaviour can subscribe to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Contacts between entities.
    Contacts,
    /// Voxel bodies fragmenting.
    Destruction,
    /// Animation events and status changes.
    Animation,
}

/// A behaviour to add.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The entity the behaviour is on.
    pub entity: Handle,
    /// The component the behaviour implements, as its two words.
    pub component: (u64, u64),
    /// The type name of the component.
    pub kind: String,
    /// Whether the component is authored enabled.
    pub enabled: bool,
}

/// One behaviour and its lifecycle state.
#[derive(Debug)]
pub(super) struct Slot {
    /// The id.
    pub(super) id: SlotId,
    /// The entity.
    pub(super) entity: Handle,
    /// The component.
    pub(super) component: (u64, u64),
    /// The component type.
    pub(super) kind: String,
    /// The profiler name interned for the component type.
    pub(super) profile_name: u32,
    /// Whether the behaviour asked to be enabled.
    pub(super) enabled: bool,
    /// Whether it was initialized.
    pub(super) initialized: bool,
    /// Whether it is enabled in the scene.
    pub(super) active: bool,
}

/// The behaviours, ordered by id, and the lists of subscribers.
#[derive(Debug, Default)]
pub(super) struct Slots {
    /// The slots in execution order.
    list: Vec<Slot>,
    /// The subscribers of each kind, in the order they subscribed.
    subscribers: [Vec<SlotId>; 3],
    /// The id the next slot gets.
    next: SlotId,
}

/// The position of a kind in the subscriber lists.
const fn position(kind: Channel) -> usize {
    match kind {
        Channel::Contacts => 0,
        Channel::Destruction => 1,
        Channel::Animation => 2,
    }
}

impl Slots {
    /// Adds a batch. Each batch is ordered by entity index, entity generation
    /// and component, then appended; the ids come back in the order the
    /// entries were given.
    pub(super) fn add(&mut self, entries: &[Entry]) -> Vec<SlotId> {
        let mut order: Vec<usize> = (0..entries.len()).collect();
        order.sort_by_key(|&index| {
            entries
                .get(index)
                .map(|entry| (entry.entity.index, entry.entity.generation, entry.component))
        });
        let mut ids = vec![0; entries.len()];
        for index in order {
            let (Some(entry), Some(id)) = (entries.get(index), ids.get_mut(index)) else {
                continue;
            };
            self.next += 1;
            *id = self.next;
            self.list.push(Slot {
                id: self.next,
                entity: entry.entity,
                component: entry.component,
                kind: entry.kind.clone(),
                profile_name: names::intern(&entry.kind),
                enabled: entry.enabled,
                initialized: false,
                active: false,
            });
        }
        ids
    }

    /// The number of behaviours.
    pub(super) fn len(&self) -> usize {
        self.list.len()
    }

    /// The slots in execution order.
    pub(super) fn all(&self) -> &[Slot] {
        &self.list
    }

    /// The slots in execution order, mutably.
    pub(super) fn all_mut(&mut self) -> &mut [Slot] {
        &mut self.list
    }

    /// The position of a slot.
    fn position_of(&self, id: SlotId) -> Option<usize> {
        self.list.binary_search_by_key(&id, |slot| slot.id).ok()
    }

    /// The slot with an id.
    pub(super) fn get(&self, id: SlotId) -> Option<&Slot> {
        let index = self.position_of(id)?;
        self.list.get(index)
    }

    /// The slot with an id, mutably.
    pub(super) fn get_mut(&mut self, id: SlotId) -> Option<&mut Slot> {
        let index = self.position_of(id)?;
        self.list.get_mut(index)
    }

    /// Marks every slot from an id onward initialized.
    pub(super) fn initialize_from(&mut self, first: SlotId) {
        for slot in self.list.iter_mut().filter(|slot| slot.id >= first) {
            slot.initialized = true;
        }
    }

    /// Subscribes a slot, once.
    pub(super) fn subscribe(&mut self, kind: Channel, id: SlotId) {
        if self.position_of(id).is_none() {
            return;
        }
        if let Some(list) = self.subscribers.get_mut(position(kind))
            && !list.contains(&id)
        {
            list.push(id);
        }
    }

    /// The active subscribers of a kind, in the order they subscribed.
    pub(super) fn listening(&self, kind: Channel) -> Vec<SlotId> {
        let Some(list) = self.subscribers.get(position(kind)) else {
            return Vec::new();
        };
        list.iter()
            .copied()
            .filter(|&id| {
                self.position_of(id)
                    .and_then(|index| self.list.get(index))
                    .is_some_and(|slot| slot.active)
            })
            .collect()
    }

    /// Removes a slot from every list of subscribers.
    pub(super) fn forget(&mut self, id: SlotId) {
        for list in &mut self.subscribers {
            list.retain(|&other| other != id);
        }
    }

    /// Removes a slot and its subscriptions.
    pub(super) fn release(&mut self, id: SlotId) {
        self.forget(id);
        if let Some(index) = self.position_of(id) {
            self.list.remove(index);
        }
    }

    /// Removes every slot and subscription; the ids keep counting.
    pub(super) fn clear(&mut self) {
        self.list.clear();
        for list in &mut self.subscribers {
            list.clear();
        }
    }
}
