//! The C ABI through which the C++ engine calls the reader.
//!
//! Ownership never crosses the boundary: the caller owns the input bytes and
//! both output buffers, this side only reads the first and writes into the
//! others, and nothing is allocated for the caller to free. A buffer that is
//! too small is reported with the size it needs, and the caller retries.

#![allow(
    unsafe_code,
    reason = "this module is the one place that turns the caller's raw pointers into slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use crate::encode::encode;
use crate::error::Kind;
use crate::reader::read;

/// The outcome of [`voxel_vox_parse`], mirrored by `VoxelVoxStatus` in C++.
#[repr(i32)]
#[derive(Clone, Copy)]
enum Status {
    /// The model was parsed and written to the output.
    Ok = 0,
    /// The output buffer is too small; its `length` is the size needed.
    BufferTooSmall = 1,
    /// The caller should throw `std::runtime_error`.
    Runtime = 2,
    /// The caller should throw `std::invalid_argument`.
    InvalidArgument = 3,
    /// The caller should throw `std::out_of_range`.
    OutOfRange = 4,
    /// A caller bug or an internal failure; the caller should throw
    /// `std::runtime_error`.
    Internal = 5,
}

impl From<Kind> for Status {
    /// Maps a failure class to its status.
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Runtime => Self::Runtime,
            Kind::InvalidArgument => Self::InvalidArgument,
            Kind::OutOfRange => Self::OutOfRange,
        }
    }
}

/// A caller-owned byte buffer the reader writes into, mirrored by
/// `VoxelVoxBuffer` in C++.
#[repr(C)]
pub struct Buffer {
    /// The first byte, or null when `capacity` is zero.
    data: *mut u8,
    /// The number of bytes that may be written.
    capacity: usize,
    /// Set to the number of bytes the full content needs.
    length: usize,
}

impl Buffer {
    /// Records the full length of `content` and copies as much of it as fits.
    /// Returns whether all of it fit.
    ///
    /// # Safety
    ///
    /// `data` must be valid for writes of `capacity` bytes, or `capacity` must
    /// be zero.
    unsafe fn fill(&mut self, content: &[u8]) -> bool {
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

/// Reports a failure: writes its message, truncated, and returns its status.
///
/// # Safety
///
/// `message` must satisfy the contract of [`Buffer::fill`].
unsafe fn fail(message: &mut Buffer, status: Status, text: &str) -> i32 {
    // SAFETY: the caller guarantees `message` is writable for its capacity.
    unsafe { message.fill(text.as_bytes()) };
    status as i32
}

/// Parses `.vox` bytes into the flat layout of the `encode` module.
///
/// Returns a [`Status`] as an `int32_t`. On `Ok`, `output.length` is the number
/// of bytes written. On `BufferTooSmall`, `output.length` is the number needed
/// and nothing meaningful was written; call again with a buffer that large. On
/// any other status, `message` holds a UTF-8 description, truncated to its
/// capacity, and `message.length` is its full length.
///
/// # Safety
///
/// - `bytes` must be valid for reads of `length` bytes, or `length` must be
///   zero, in which case `bytes` may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `bytes` or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_vox_parse(
    bytes: *const u8,
    length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees both pointers are valid and unaliased.
    let (Some(output), Some(message)) = (unsafe { output.as_mut() }, unsafe { message.as_mut() })
    else {
        return Status::Internal as i32;
    };
    let input: &[u8] = if length == 0 {
        &[]
    } else if bytes.is_null() {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe { fail(message, Status::Internal, "vox input pointer is null") };
    } else {
        // SAFETY: the caller guarantees `bytes` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(bytes, length) }
    };
    let parsed = catch_unwind(AssertUnwindSafe(|| {
        read(input).and_then(|model| encode(&model))
    }));
    match parsed {
        Ok(Ok(encoded)) => {
            // SAFETY: the caller guarantees `output` is writable for its capacity.
            if unsafe { output.fill(&encoded) } {
                Status::Ok as i32
            } else {
                Status::BufferTooSmall as i32
            }
        }
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Ok(Err(error)) => unsafe { fail(message, Status::from(error.kind()), error.message()) },
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(_) => unsafe { fail(message, Status::Internal, "vox reader panicked") },
    }
}
