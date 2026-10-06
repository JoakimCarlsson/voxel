//! Shared mutable access to disjoint parts of one slice, the single place where
//! the parallel stages need unsafe code.
//!
//! The colouring of the constraint graph and the block decomposition of the
//! world phases guarantee that concurrent users touch different items. The
//! borrow checker cannot see that guarantee, so [`Slice`] hands out
//! references through unsafe methods whose callers state it.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "disjoint items of one slice are handed to different threads, the colouring and block decomposition being the disjointness guarantee"
)]

use std::marker::PhantomData;
use std::ops::Range;

/// A copyable handle to a mutable slice that several threads use at once, each
/// on items no other thread touches.
pub(crate) struct Slice<'a, T> {
    /// First item of the slice.
    ptr: *mut T,
    /// Number of items.
    len: usize,
    /// Keeps the exclusive borrow of the slice alive.
    marker: PhantomData<&'a mut [T]>,
}

impl<T> Clone for Slice<'_, T> {
    /// Copies the handle.
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Slice<'_, T> {}

/// Sound because the handle only moves items' references to other threads, as
/// `&mut T` would, and every use of them is bound by the contracts of the
/// unsafe accessors.
unsafe impl<T: Send> Send for Slice<'_, T> {}

/// Sound under the same contracts: the accessors are unsafe and require that
/// concurrent users never touch the same item.
unsafe impl<T: Send> Sync for Slice<'_, T> {}

impl<'a, T> Slice<'a, T> {
    /// Wraps a slice for the duration of its exclusive borrow.
    pub(crate) fn new(slice: &'a mut [T]) -> Self {
        Self {
            ptr: slice.as_mut_ptr(),
            len: slice.len(),
            marker: PhantomData,
        }
    }

    /// Returns a shared reference to an item.
    ///
    /// # Safety
    ///
    /// No thread may write the item while the reference lives.
    pub(crate) unsafe fn get(&self, index: usize) -> &'a T {
        assert!(index < self.len, "shared slice index out of range");
        unsafe { &*self.ptr.add(index) }
    }

    /// Returns an exclusive reference to an item.
    ///
    /// # Safety
    ///
    /// No other thread may read or write the item, and no other reference to
    /// it may live, while the reference lives.
    pub(crate) unsafe fn get_mut(&self, index: usize) -> &'a mut T {
        assert!(index < self.len, "shared slice index out of range");
        unsafe { &mut *self.ptr.add(index) }
    }

    /// Returns a shared reference to a range of items.
    ///
    /// # Safety
    ///
    /// No thread may write an item of the range while the reference lives.
    pub(crate) unsafe fn range(&self, range: Range<usize>) -> &'a [T] {
        assert!(
            range.start <= range.end && range.end <= self.len,
            "shared slice range out of bounds"
        );
        unsafe { std::slice::from_raw_parts(self.ptr.add(range.start), range.len()) }
    }

    /// Returns an exclusive reference to a range of items.
    ///
    /// # Safety
    ///
    /// No other thread may read or write an item of the range, and no other
    /// reference to one may live, while the reference lives.
    pub(crate) unsafe fn range_mut(&self, range: Range<usize>) -> &'a mut [T] {
        assert!(
            range.start <= range.end && range.end <= self.len,
            "shared slice range out of bounds"
        );
        unsafe { std::slice::from_raw_parts_mut(self.ptr.add(range.start), range.len()) }
    }
}
