//! The `.vox` parser call.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::buffer::Buffer;
use super::status::Status;
use super::vox_layout::encode;
use voxel_vox::read;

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
