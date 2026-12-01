//! A set of handles that is filled a handle at a time and emptied whole.

use voxel_slot::Handle;

/// Handles waiting for something to be done with them, each held once however
/// often it is added, so that the set stays as small as what it names when
/// nothing empties it for a long time.
///
/// A handle is told from another by its index: of two handles of one slot,
/// the one added first is the one kept until the set is emptied.
#[derive(Clone, Debug, Default)]
pub(crate) struct HandleSet {
    /// The handles, in the order they were added.
    items: Vec<Handle>,
    /// Whether a handle of each index is in `items`.
    held: Vec<bool>,
}

impl HandleSet {
    /// Adds a handle unless one of its index is held.
    pub(crate) fn insert(&mut self, handle: Handle) {
        let index = handle.index as usize;
        if self.held.len() <= index {
            self.held.resize(index + 1, false);
        }
        if !self.held[index] {
            self.held[index] = true;
            self.items.push(handle);
        }
    }

    /// Moves every handle to the end of `out`, in the order they were added,
    /// and leaves the set empty.
    pub(crate) fn drain_into(&mut self, out: &mut Vec<Handle>) {
        for handle in &self.items {
            self.held[handle.index as usize] = false;
        }
        out.append(&mut self.items);
    }
}
