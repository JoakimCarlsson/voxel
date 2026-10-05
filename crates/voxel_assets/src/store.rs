//! The values of one asset kind, kept in the slots the cache bookkeeping hands
//! out.

use std::sync::Arc;

/// Holds the values of one asset kind by slot, with the key each was cached
/// under. Values are shared, so a handle stays valid while its slot changes
/// hands.
#[derive(Debug)]
pub(crate) struct Store<T> {
    /// The entry of each slot.
    slots: Vec<Option<(String, Arc<T>)>>,
}

impl<T> Default for Store<T> {
    /// An empty store.
    fn default() -> Self {
        Self { slots: Vec::new() }
    }
}

impl<T> Store<T> {
    /// The value in a slot.
    pub(crate) fn get(&self, slot: u32) -> Option<Arc<T>> {
        self.slots
            .get(slot as usize)?
            .as_ref()
            .map(|(_, value)| Arc::clone(value))
    }

    /// Stores a value in a slot, replacing what it held, and returns it.
    pub(crate) fn put(&mut self, slot: u32, key: &str, value: T) -> Arc<T> {
        let index = slot as usize;
        if index >= self.slots.len() {
            self.slots.resize_with(index + 1, || None);
        }
        let value = Arc::new(value);
        if let Some(entry) = self.slots.get_mut(index) {
            *entry = Some((key.to_owned(), Arc::clone(&value)));
        }
        value
    }

    /// Drops the value in a slot, returning the key it was cached under; a slot
    /// out of range or empty yields nothing.
    pub(crate) fn drop_slot(&mut self, slot: u32) -> Option<String> {
        self.slots
            .get_mut(slot as usize)?
            .take()
            .map(|(key, _)| key)
    }

    /// Drops every value and returns the keys they were cached under.
    pub(crate) fn clear(&mut self) -> Vec<String> {
        self.slots.drain(..).flatten().map(|(key, _)| key).collect()
    }
}
