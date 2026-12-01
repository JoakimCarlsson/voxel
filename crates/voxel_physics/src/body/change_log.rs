//! The list of rigid body slots that changed since the world last looked.

use std::mem;
use std::sync::{Arc, Mutex, PoisonError};

/// A shared, ordered list of body slots. Bodies push their slot once when they
/// change and the world takes the whole list. Clones share the same list.
#[derive(Clone, Debug, Default)]
pub struct ChangeLog {
    /// Slots in the order the bodies reported them.
    slots: Arc<Mutex<Vec<u32>>>,
}

impl ChangeLog {
    /// Creates an empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a slot.
    pub fn push(&self, slot: u32) {
        self.lock().push(slot);
    }

    /// Removes and returns every slot in the order it was pushed.
    pub fn take(&self) -> Vec<u32> {
        mem::take(&mut *self.lock())
    }

    /// Appends every waiting slot to `slots`, leaving the log as it is.
    pub fn copy_to(&self, slots: &mut Vec<u32>) {
        slots.extend_from_slice(&self.lock());
    }

    /// Tells whether no slot is waiting.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Locks the list, ignoring poisoning because the list holds plain data.
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<u32>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
