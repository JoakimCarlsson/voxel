//! The cache of global transforms: which are stale, which are waiting to be
//! written to their consumers, and the counters of the work done.

use voxel_math::Transform;
use voxel_slot::Handle;

/// One cached global transform.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    /// The last resolved global transform.
    pub(crate) global: Transform,
    /// Whether the entity or an ancestor changed since it was resolved.
    pub(crate) stale: bool,
    /// Whether the transform still has to be written to its consumers.
    pub(crate) pending: bool,
}

impl Default for Slot {
    /// A stale transform with nothing pending.
    fn default() -> Self {
        Self {
            global: Transform::IDENTITY,
            stale: true,
            pending: false,
        }
    }
}

/// One entry of the cache: a slot and the generation it belongs to.
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    /// The generation of the entity, zero when vacant.
    generation: u32,
    /// The cached transform.
    slot: Slot,
}

/// Cached global transforms by entity.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    /// The entries by entity index.
    entries: Vec<Entry>,
}

impl Cache {
    /// Starts caching an entity.
    pub(crate) fn add(&mut self, entity: Handle) {
        let index = entity.index as usize;
        if self.entries.len() <= index {
            self.entries.resize(index + 1, Entry::default());
        }
        if let Some(entry) = self.entries.get_mut(index) {
            *entry = Entry {
                generation: entity.generation,
                slot: Slot::default(),
            };
        }
    }

    /// Stops caching an entity.
    pub(crate) fn remove(&mut self, entity: Handle) {
        if self.live(entity)
            && let Some(entry) = self.entries.get_mut(entity.index as usize)
        {
            *entry = Entry::default();
        }
    }

    /// The slot of an entity.
    pub(crate) fn find(&self, entity: Handle) -> Option<&Slot> {
        if !self.live(entity) {
            return None;
        }
        self.entries
            .get(entity.index as usize)
            .map(|entry| &entry.slot)
    }

    /// The slot of an entity, for editing.
    pub(crate) fn find_mut(&mut self, entity: Handle) -> Option<&mut Slot> {
        if !self.live(entity) {
            return None;
        }
        self.entries
            .get_mut(entity.index as usize)
            .map(|entry| &mut entry.slot)
    }

    /// Whether an entity is cached.
    fn live(&self, entity: Handle) -> bool {
        entity.is_valid()
            && self
                .entries
                .get(entity.index as usize)
                .is_some_and(|entry| entry.generation == entity.generation)
    }
}

/// An entity and the global transform to write to its consumers.
#[derive(Clone, Copy, Debug)]
pub struct Resolved {
    /// The entity.
    pub entity: Handle,
    /// Its global transform.
    pub global: Transform,
}

/// The work the cache did since the counters were last published.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// The dirty roots resolved.
    pub dirty: usize,
    /// The transforms marked stale.
    pub invalidated: u64,
    /// The transforms recomputed.
    pub resolved: u64,
    /// The transforms written to their consumers.
    pub synchronized: u64,
}
