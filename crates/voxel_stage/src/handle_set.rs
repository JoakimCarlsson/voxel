//! A set of handles that is filled a handle at a time and emptied whole.

use voxel_slot::Handle;

/// Handles waiting for something to be done with them, each held once however
/// often it is added, so that the set stays as small as what it names when
/// nothing empties it for a long time.
///
/// A handle is told from another by its index: of two handles of one slot,
/// the one added last is the one kept, since the slot can only have been
/// given to the later one after the earlier one died.
#[derive(Clone, Debug, Default)]
pub(crate) struct HandleSet {
    /// The handles, in the order their slots were first added.
    items: Vec<Handle>,
    /// One more than the place in `items` of the handle of each index; zero
    /// when none is held.
    places: Vec<u32>,
}

impl HandleSet {
    /// Adds a handle, in place of the handle of its index when one is held.
    pub(crate) fn insert(&mut self, handle: Handle) {
        let index = handle.index as usize;
        if self.places.len() <= index {
            self.places.resize(index + 1, 0);
        }
        match self.places[index].checked_sub(1) {
            Some(place) => self.items[place as usize] = handle,
            None => {
                self.items.push(handle);
                self.places[index] = self.items.len() as u32;
            }
        }
    }

    /// Moves every handle to the end of `out`, in the order their slots were
    /// first added, and leaves the set empty.
    pub(crate) fn drain_into(&mut self, out: &mut Vec<Handle>) {
        for handle in &self.items {
            self.places[handle.index as usize] = 0;
        }
        out.append(&mut self.items);
    }
}

#[cfg(test)]
mod tests {
    //! Which handle of a slot a set keeps.

    use super::HandleSet;
    use voxel_slot::Handle;

    /// A slot that was freed and given out again while its first handle
    /// waited is held as the handle that is live.
    #[test]
    fn the_later_handle_of_a_slot_is_kept() {
        let mut set = HandleSet::default();
        let stale = Handle {
            index: 3,
            generation: 1,
        };
        let live = Handle {
            index: 3,
            generation: 2,
        };
        let other = Handle {
            index: 5,
            generation: 1,
        };
        set.insert(stale);
        set.insert(other);
        set.insert(live);
        let mut out = Vec::new();
        set.drain_into(&mut out);
        assert_eq!(out, vec![live, other]);
        set.insert(stale);
        out.clear();
        set.drain_into(&mut out);
        assert_eq!(out, vec![stale]);
    }
}
