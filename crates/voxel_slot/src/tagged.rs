//! Kind-tagged generational handles and the slot map that issues them.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// A generational index naming an object of the kind selected by `Tag`.
///
/// `Tag` is a marker only: the handle is `Copy`, comparable, orderable and
/// hashable whatever `Tag` implements. Handles order by index, then
/// generation. The default handle has generation zero and is never valid.
pub struct Handle<Tag> {
    /// Slot index of the object.
    pub index: u32,
    /// Generation of the slot when the handle was issued; zero is never issued.
    pub generation: u32,
    /// Marker for the kind of object; adds no bounds and no size.
    tag: PhantomData<fn() -> Tag>,
}

impl<Tag> Handle<Tag> {
    /// Builds a handle from its parts.
    pub const fn new(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            tag: PhantomData,
        }
    }

    /// Tells whether the handle was issued, which is when its generation is
    /// nonzero.
    pub const fn valid(&self) -> bool {
        self.generation != 0
    }
}

impl<Tag> Clone for Handle<Tag> {
    /// Copies the handle.
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for Handle<Tag> {}

impl<Tag> Default for Handle<Tag> {
    /// Returns the invalid handle with index and generation zero.
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl<Tag> PartialEq for Handle<Tag> {
    /// Compares index and generation.
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}

impl<Tag> Eq for Handle<Tag> {}

impl<Tag> Hash for Handle<Tag> {
    /// Hashes index and generation.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}

impl<Tag> PartialOrd for Handle<Tag> {
    /// Orders by index, then generation.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Tag> Ord for Handle<Tag> {
    /// Orders by index, then generation.
    fn cmp(&self, other: &Self) -> Ordering {
        self.index
            .cmp(&other.index)
            .then(self.generation.cmp(&other.generation))
    }
}

impl<Tag> fmt::Debug for Handle<Tag> {
    /// Formats the handle as `Handle(index, generation)`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Handle({}, {})", self.index, self.generation)
    }
}

/// The error returned when a handle does not refer to a live value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaleHandle;

impl fmt::Display for StaleHandle {
    /// Writes the message the engine throws.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Handle does not refer to a live object")
    }
}

impl std::error::Error for StaleHandle {}

/// A value cell with the generation that guards its handles.
pub struct Slot<T> {
    /// The stored value, or `None` while the slot is free.
    value: Option<T>,
    /// Generation handed out with the next handle of this slot, starting at 1.
    generation: u32,
    /// Position of the slot's handle in the dense live list while occupied.
    live_position: usize,
}

impl<T> Slot<T> {
    /// Returns the value of the cell mutably when it is occupied with the
    /// given generation, as [`SlotMap::find_mut`] does for a handle.
    pub fn value_mut(&mut self, generation: u32) -> Option<&mut T> {
        if self.generation == generation {
            self.value.as_mut()
        } else {
            None
        }
    }
}

/// Generational storage that hands out stable handles and lists live handles
/// in insertion-swap order.
///
/// Observable behaviour matches `SlotMap`: the most recently freed
/// index is reused first, a new slot starts at generation 1, erasing
/// increments the generation with wrapping arithmetic, and erasing moves the
/// last live handle into the erased handle's position in
/// [`handles`](Self::handles). Erasing costs O(1) here; the engine
/// searches linearly for the same position.
pub struct SlotMap<T, Tag> {
    /// Slots indexed by handle index.
    slots: Vec<Slot<T>>,
    /// Free slot indices, reused from the back.
    free: Vec<u32>,
    /// Live handles in dense iteration order.
    live: Vec<Handle<Tag>>,
}

impl<T, Tag> Default for SlotMap<T, Tag> {
    /// Returns an empty map.
    fn default() -> Self {
        Self::new()
    }
}

impl<T, Tag> SlotMap<T, Tag> {
    /// Creates an empty map.
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: Vec::new(),
        }
    }

    /// Stores a value in a free or new slot and returns its handle.
    pub fn emplace(&mut self, value: T) -> Handle<Tag> {
        let live_position = self.live.len();
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                self.slots.push(Slot {
                    value: None,
                    generation: 1,
                    live_position: 0,
                });
                u32::try_from(self.slots.len() - 1).unwrap_or(u32::MAX)
            }
        };
        let generation = match self.slots.get_mut(index as usize) {
            Some(slot) => {
                slot.value = Some(value);
                slot.live_position = live_position;
                slot.generation
            }
            None => 0,
        };
        let handle = Handle::new(index, generation);
        self.live.push(handle);
        handle
    }

    /// Tests whether a handle refers to a live value, which is when its slot
    /// is occupied with the same generation.
    pub fn contains(&self, handle: Handle<Tag>) -> bool {
        self.find(handle).is_some()
    }

    /// Looks up a value, returning `None` when the handle is stale.
    pub fn find(&self, handle: Handle<Tag>) -> Option<&T> {
        let slot = self.slots.get(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Looks up a value mutably, returning `None` when the handle is stale.
    pub fn find_mut(&mut self, handle: Handle<Tag>) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Looks up a value that must exist.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale, where the engine throws
    /// `std::out_of_range`.
    #[allow(
        clippy::expect_used,
        reason = "a stale handle here is a broken internal invariant, as a throwing lookup"
    )]
    pub fn at(&self, handle: Handle<Tag>) -> &T {
        self.find(handle)
            .expect("Handle does not refer to a live object")
    }

    /// Looks up a value that must exist, mutably.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale, where the engine throws
    /// `std::out_of_range`.
    #[allow(
        clippy::expect_used,
        reason = "a stale handle here is a broken internal invariant, as a throwing lookup"
    )]
    pub fn at_mut(&mut self, handle: Handle<Tag>) -> &mut T {
        self.find_mut(handle)
            .expect("Handle does not refer to a live object")
    }

    /// Returns the value cells indexed by handle index, for a caller that
    /// hands the cells of distinct handles to different threads. The values
    /// are reached with [`Slot::value_mut`]; the cells cannot be added,
    /// removed or freed through the slice.
    pub fn slots_mut(&mut self) -> &mut [Slot<T>] {
        &mut self.slots
    }

    /// Removes a value, invalidates its handle and returns the value.
    ///
    /// The last live handle takes the erased handle's position in
    /// [`handles`](Self::handles).
    ///
    /// # Errors
    ///
    /// Returns [`StaleHandle`] when the handle does not refer to a live value.
    pub fn erase(&mut self, handle: Handle<Tag>) -> Result<T, StaleHandle> {
        let slot = self
            .slots
            .get_mut(handle.index as usize)
            .ok_or(StaleHandle)?;
        if slot.generation != handle.generation {
            return Err(StaleHandle);
        }
        let position = slot.live_position;
        let value = slot.value.take().ok_or(StaleHandle)?;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(handle.index);
        self.live.swap_remove(position);
        if let Some(moved) = self.live.get(position)
            && let Some(moved_slot) = self.slots.get_mut(moved.index as usize)
        {
            moved_slot.live_position = position;
        }
        Ok(value)
    }

    /// Counts live values.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Tells whether no value is live.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Lists live handles in dense iteration order. The slice is invalidated
    /// by [`emplace`](Self::emplace) and [`erase`](Self::erase).
    pub fn handles(&self) -> &[Handle<Tag>] {
        &self.live
    }
}
