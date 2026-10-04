//! The caller-owned byte buffer every call that returns variable-sized data
//! writes into, so that no allocation ever crosses the boundary.

#![allow(
    unsafe_code,
    reason = "this module turns the caller's raw buffer pointer into a slice"
)]

use std::slice;

/// A caller-owned byte buffer the reader writes into, mirrored by
/// `VoxelVoxBuffer` in C++.
#[repr(C)]
pub struct Buffer {
    /// The first byte, or null when `capacity` is zero.
    pub(super) data: *mut u8,
    /// The number of bytes that may be written.
    pub(super) capacity: usize,
    /// Set to the number of bytes the full content needs.
    pub(super) length: usize,
}

impl Buffer {
    /// Records the full length of `content` and copies as much of it as fits.
    /// Returns whether all of it fit.
    ///
    /// # Safety
    ///
    /// `data` must be valid for writes of `capacity` bytes, or `capacity` must
    /// be zero.
    pub(super) unsafe fn fill(&mut self, content: &[u8]) -> bool {
        self.length = content.len();
        let copied = content.len().min(self.capacity);
        if copied > 0 {
            // SAFETY: `copied` is at most `capacity`, which the caller
            // guarantees is writable, and `copied > 0` implies `data` is not
            // null because a null buffer has zero capacity.
            let target = unsafe { slice::from_raw_parts_mut(self.data, copied) };
            target.copy_from_slice(content.get(..copied).unwrap_or_default());
        }
        content.len() <= self.capacity
    }
}

/// The size of the buffer, asserted against `sizeof(VoxelVoxBuffer)`.
const _: () = assert!(size_of::<Buffer>() == 24);
