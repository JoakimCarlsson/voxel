//! The PNG encoder call.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use voxel_image::{PngError, encode_png};

use super::buffer::Buffer;
use super::call::fail;
use super::status::Status;

/// Encodes RGBA8 pixels as a PNG file.
///
/// Returns a [`Status`] as an `int32_t`. On `Ok`, `output.length` is the number
/// of bytes written. On `BufferTooSmall`, `output.length` is the number needed
/// and the caller repeats the call with a buffer that large. On
/// `InvalidArgument`, the image is empty or has too few pixels, and on any other
/// status, `message` holds a UTF-8 description, truncated to its capacity, and
/// `message.length` is its full length.
///
/// # Safety
///
/// - `pixels` must be valid for reads of `length` bytes, or `length` must be
///   zero, in which case `pixels` may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `pixels` or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_png_encode(
    width: u32,
    height: u32,
    pixels: *const u8,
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
    } else if pixels.is_null() {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe { fail(message, Status::Internal, "png pixel pointer is null") };
    } else {
        // SAFETY: the caller guarantees `pixels` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(pixels, length) }
    };
    match catch_unwind(AssertUnwindSafe(|| encode_png(width, height, input))) {
        Ok(Ok(bytes)) => {
            // SAFETY: the caller guarantees `output` is writable for its capacity.
            if unsafe { output.fill(&bytes) } {
                Status::Ok as i32
            } else {
                Status::BufferTooSmall as i32
            }
        }
        Ok(Err(error @ (PngError::Empty | PngError::Short))) => {
            // SAFETY: the caller guarantees `message` is writable for its capacity.
            unsafe { fail(message, Status::InvalidArgument, &error.to_string()) }
        }
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(_) => unsafe { fail(message, Status::Internal, "png call panicked") },
    }
}
