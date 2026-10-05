//! The shared shape of the calls that take a request of bytes and answer in a
//! caller-owned buffer: the pointer checks, the buffer protocol, and the mapping
//! of a failure or a panic to a status.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::buffer::Buffer;
use super::status::Status;

/// Runs `operation` over the request and writes its answer.
///
/// Returns a [`Status`] as an `int32_t`. On `Ok`, `output.length` is the number
/// of bytes written. On `BufferTooSmall`, `output.length` is the number needed
/// and the caller repeats the call with a buffer that large. On any other
/// status, `message` holds a UTF-8 description, truncated to its capacity, and
/// `message.length` is its full length. `subject` names the call in the
/// messages of a null input and of a panic.
///
/// # Safety
///
/// - `input` must be valid for reads of `length` bytes, or `length` must be
///   zero, in which case `input` may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `input` or each other.
pub(super) unsafe fn answer(
    subject: &str,
    input: *const u8,
    length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
    operation: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
) -> i32 {
    // SAFETY: the caller guarantees both pointers are valid and unaliased.
    let (Some(output), Some(message)) = (unsafe { output.as_mut() }, unsafe { message.as_mut() })
    else {
        return Status::Internal as i32;
    };
    let request: &[u8] = if length == 0 {
        &[]
    } else if input.is_null() {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe {
            fail(
                message,
                Status::Internal,
                &format!("{subject} input pointer is null"),
            )
        };
    } else {
        // SAFETY: the caller guarantees `input` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(input, length) }
    };
    match catch_unwind(AssertUnwindSafe(|| operation(request))) {
        Ok(Ok(answer)) => {
            // SAFETY: the caller guarantees `output` is writable for its capacity.
            if unsafe { output.fill(&answer) } {
                Status::Ok as i32
            } else {
                Status::BufferTooSmall as i32
            }
        }
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Ok(Err(text)) => unsafe { fail(message, Status::Runtime, &text) },
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(_) => unsafe {
            fail(
                message,
                Status::Internal,
                &format!("{subject} call panicked"),
            )
        },
    }
}

/// Reports a failure: writes its message, truncated, and returns its status.
///
/// # Safety
///
/// `message` must satisfy the contract of [`Buffer::fill`].
pub(super) unsafe fn fail(message: &mut Buffer, status: Status, text: &str) -> i32 {
    // SAFETY: the caller guarantees `message` is writable for its capacity.
    unsafe { message.fill(text.as_bytes()) };
    status as i32
}
