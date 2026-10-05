//! Generational handles and the slot map that issues them, with the issue and
//! iteration order of the C++ engine's `SlotMap`.

pub mod tagged;

/// A reference to an object in a [`SlotMap`] that goes stale when the object is
/// removed. A generation of zero is the invalid handle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Handle {
    /// The slot the object lives in.
    pub index: u32,
    /// How many objects have lived in the slot before this one, plus one.
    pub generation: u32,
}

impl Handle {
    /// Reports whether the handle can name an object at all.
    pub fn is_valid(self) -> bool {
        self.generation != 0
    }
}

/// One slot of a [`SlotMap`].
struct Slot<T> {
    /// The object, when the slot is occupied.
    value: Option<T>,
    /// The generation the next object in the slot gets.
    generation: u32,
}

/// Objects addressed by [`Handle`]. Freed slots are reused last in, first out,
/// and removal swaps the last live handle into the vacated place in the live
/// list, exactly as the C++ container does.
pub struct SlotMap<T> {
    /// Every slot ever made.
    slots: Vec<Slot<T>>,
    /// The indices of vacant slots.
    free: Vec<u32>,
    /// The handles of occupied slots in insertion order, disturbed by removals.
    live: Vec<Handle>,
}

impl<T> Default for SlotMap<T> {
    /// Creates an empty map.
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: Vec::new(),
        }
    }
}

impl<T> SlotMap<T> {
    /// Stores a value and returns its handle.
    pub fn insert(&mut self, value: T) -> Handle {
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            self.slots.push(Slot {
                value: None,
                generation: 1,
            });
            u32::try_from(self.slots.len() - 1).unwrap_or(u32::MAX)
        };
        let handle = match self.slots.get_mut(index as usize) {
            Some(slot) => {
                slot.value = Some(value);
                Handle {
                    index,
                    generation: slot.generation,
                }
            }
            None => Handle::default(),
        };
        self.live.push(handle);
        handle
    }

    /// Reports whether the handle names a live object.
    pub fn contains(&self, handle: Handle) -> bool {
        self.get(handle).is_some()
    }

    /// The object a handle names, if it is live.
    pub fn get(&self, handle: Handle) -> Option<&T> {
        let slot = self.slots.get(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// The object a handle names, mutably, if it is live.
    pub fn get_mut(&mut self, handle: Handle) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Removes the object a handle names and returns it.
    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(handle.index);
        if let Some(position) = self.live.iter().position(|&live| live == handle) {
            self.live.swap_remove(position);
        }
        Some(value)
    }

    /// The number of live objects.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Reports whether no object is live.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// The handles of the live objects in the container's order.
    pub fn handles(&self) -> &[Handle] {
        &self.live
    }
}
