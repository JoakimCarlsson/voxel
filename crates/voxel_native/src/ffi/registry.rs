//! A registry that names objects by nonzero integer tokens, so that no pointer
//! to Rust memory ever crosses the boundary.

use std::sync::{Arc, PoisonError, RwLock};

/// One slot of a [`Registry`].
struct Slot<T> {
    /// The generation of the object in the slot.
    generation: u32,
    /// The object, while it lives.
    value: Option<Arc<T>>,
}

/// Objects addressed by token: the generation in the high half and the slot
/// number plus one in the low half.
pub(super) struct Registry<T> {
    /// Every slot ever made.
    slots: RwLock<Vec<Slot<T>>>,
}

impl<T> Registry<T> {
    /// Creates an empty registry.
    pub(super) const fn new() -> Self {
        Self {
            slots: RwLock::new(Vec::new()),
        }
    }

    /// Stores an object and returns its token.
    pub(super) fn insert(&self, value: T) -> u64 {
        let mut slots = self.slots.write().unwrap_or_else(PoisonError::into_inner);
        let index = slots
            .iter()
            .position(|slot| slot.value.is_none())
            .unwrap_or_else(|| {
                slots.push(Slot {
                    generation: 0,
                    value: None,
                });
                slots.len() - 1
            });
        let Some(slot) = slots.get_mut(index) else {
            return 0;
        };
        slot.generation = slot.generation.wrapping_add(1).max(1);
        slot.value = Some(Arc::new(value));
        (u64::from(slot.generation) << 32) | (index as u64 + 1)
    }

    /// The object a token names, if it lives.
    pub(super) fn get(&self, token: u64) -> Option<Arc<T>> {
        let index = Self::index_of(token)?;
        let generation = u32::try_from(token >> 32).ok()?;
        let slots = self.slots.read().unwrap_or_else(PoisonError::into_inner);
        let slot = slots.get(index)?;
        if slot.generation == generation {
            slot.value.clone()
        } else {
            None
        }
    }

    /// Drops the object a token names.
    pub(super) fn remove(&self, token: u64) {
        let Some(index) = Self::index_of(token) else {
            return;
        };
        let mut slots = self.slots.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = slots.get_mut(index)
            && slot.generation == u32::try_from(token >> 32).unwrap_or(0)
        {
            slot.value = None;
        }
    }

    /// The slot a token names.
    fn index_of(token: u64) -> Option<usize> {
        usize::try_from((token & 0xFFFF_FFFF).checked_sub(1)?).ok()
    }
}
