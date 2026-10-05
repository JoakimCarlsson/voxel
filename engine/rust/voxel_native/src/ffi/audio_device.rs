//! The audio output device and the compressed audio decoders, named by tokens.
//!
//! The device calls a C++ render callback on its audio thread. A decoder is a
//! file open for streaming; a whole-buffer decode parks its samples under a
//! token until the caller, who sized its buffer from the returned shape, takes
//! them.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and callbacks"
)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::slice;
use std::sync::Mutex;

use voxel_audio::{Clip, Error, Stream};
use voxel_audio_device::{Output, Render};

use super::audio_types::{ClipInfoC, format_of};
use super::buffer::Buffer;
use super::registry::Registry;

/// Fills interleaved stereo float frames; called on the audio thread.
type RenderFn = unsafe extern "C" fn(user: *mut c_void, output: *mut f32, frames: u32);

/// The caller's render callback and its user pointer.
struct Callback {
    /// The function to call.
    render: RenderFn,
    /// The value it is called with.
    user: *mut c_void,
}

// SAFETY: the caller promises the callback and its user value may be used from the
// audio thread until the device is closed, and closing joins that thread.
unsafe impl Send for Callback {}

/// The open output devices.
static DEVICES: Registry<Mutex<Output>> = Registry::new();

/// The clips decoded and not yet taken.
static CLIPS: Registry<Mutex<Option<Clip>>> = Registry::new();

/// The open streaming decoders.
static STREAMS: Registry<Mutex<Box<dyn Stream>>> = Registry::new();

/// The bytes a pointer and length describe.
///
/// # Safety
///
/// When `length` is not zero, `pointer` must be readable for `length` bytes.
unsafe fn bytes<'a>(pointer: *const u8, length: usize) -> &'a [u8] {
    if pointer.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { slice::from_raw_parts(pointer, length) }
    }
}

/// Writes a failure message and returns the failure token.
///
/// # Safety
///
/// `message` must be a valid buffer.
unsafe fn fail(message: *mut Buffer, error: &Error) -> u64 {
    // SAFETY: the caller guarantees `message` is a valid buffer.
    unsafe { (*message).fill(error.message().as_bytes()) };
    0
}

/// Opens the named output device, or the default when the name is empty, and
/// starts calling `render`. Returns the device token, or zero with `message`
/// filled. `rate` receives the rate the device runs at and `device_name` its
/// name.
///
/// # Safety
///
/// `name` must be readable for `name_length` bytes, `rate` writable, and
/// `device_name` and `message` valid buffers. `render` and `user` must stay
/// usable from the audio thread until [`voxel_audio_device_close`] returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_device_open(
    name: *const u8,
    name_length: usize,
    sample_rate: u32,
    render: RenderFn,
    user: *mut c_void,
    rate: *mut u32,
    device_name: *mut Buffer,
    message: *mut Buffer,
) -> u64 {
    // SAFETY: the caller guarantees the name.
    let name = String::from_utf8_lossy(unsafe { bytes(name, name_length) }).into_owned();
    let callback = Callback { render, user };
    let render: Render = Box::new(move |output: &mut [f32]| {
        let callback = &callback;
        let frames = u32::try_from(output.len() / 2).unwrap_or(0);
        // SAFETY: the caller guarantees the callback may run on the audio thread
        // and `output` holds `frames` stereo frames.
        unsafe { (callback.render)(callback.user, output.as_mut_ptr(), frames) };
    });
    match voxel_audio_device::open(&name, sample_rate, render) {
        Ok(output) => {
            // SAFETY: the caller guarantees both outputs.
            unsafe {
                rate.write(output.sample_rate());
                (*device_name).fill(output.name().as_bytes());
            }
            DEVICES.insert(Mutex::new(output))
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { fail(message, &error) },
    }
}

/// Stops and closes an output device. When this returns the render callback
/// is no longer running.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_device_close(device: u64) {
    DEVICES.remove(device);
}

/// Decodes a whole compressed file and parks the samples under a token.
/// Returns the token, or zero with `message` filled; `info` receives the shape.
///
/// # Safety
///
/// `data` must be readable for `length` bytes, `info` writable and `message` a
/// valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_decode(
    data: *const u8,
    length: usize,
    format: u32,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> u64 {
    // SAFETY: the caller guarantees the input.
    match voxel_audio_device::decode(unsafe { bytes(data, length) }, format_of(format)) {
        Ok(clip) => {
            // SAFETY: the caller guarantees `info` is writable.
            unsafe { info.write((*clip.info()).into()) };
            CLIPS.insert(Mutex::new(Some(clip)))
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { fail(message, &error) },
    }
}

/// Copies the samples a decode parked into `samples`, up to `capacity`, then
/// releases them. Returns the number of samples the clip held.
///
/// # Safety
///
/// `samples` must be writable for `capacity` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_decoded_take(
    clip: u64,
    samples: *mut f32,
    capacity: usize,
) -> usize {
    let Some(entry) = CLIPS.get(clip) else {
        return 0;
    };
    let taken = entry
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    CLIPS.remove(clip);
    let Some(taken) = taken else {
        return 0;
    };
    let all = taken.samples();
    let copied = all.len().min(capacity);
    if copied > 0 && !samples.is_null() {
        // SAFETY: the caller guarantees `samples` is writable for `capacity`
        // floats and `copied` is at most that.
        unsafe { slice::from_raw_parts_mut(samples, copied) }
            .copy_from_slice(all.get(..copied).unwrap_or_default());
    }
    all.len()
}

/// Opens a compressed file for streaming decode. Returns the stream token, or
/// zero with `message` filled; `info` receives the shape.
///
/// # Safety
///
/// `path` must be readable for `length` bytes, `info` writable and `message` a
/// valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_decoder_open(
    path: *const u8,
    length: usize,
    format: u32,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> u64 {
    // SAFETY: the caller guarantees the path.
    let path = PathBuf::from(String::from_utf8_lossy(unsafe { bytes(path, length) }).into_owned());
    match voxel_audio_device::open_stream(&path, format_of(format)) {
        Ok(stream) => {
            // SAFETY: the caller guarantees `info` is writable.
            unsafe { info.write((*stream.info()).into()) };
            STREAMS.insert(Mutex::new(stream))
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { fail(message, &error) },
    }
}

/// Decodes the next frames of a stream into `out`, which holds `samples`
/// floats. Returns the frames decoded; zero at the end.
///
/// # Safety
///
/// `out` must be writable for `samples` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_decoder_read(
    stream: u64,
    out: *mut f32,
    samples: usize,
) -> usize {
    let Some(entry) = STREAMS.get(stream) else {
        return 0;
    };
    if out.is_null() || samples == 0 {
        return 0;
    }
    // SAFETY: the caller guarantees `out` is writable for `samples` floats.
    let target = unsafe { slice::from_raw_parts_mut(out, samples) };
    entry
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .read(target)
}

/// Moves a stream's read position.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_decoder_seek(stream: u64, frame: i64) {
    if let Some(entry) = STREAMS.get(stream) {
        entry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .seek(frame);
    }
}

/// Closes a streaming decoder.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_decoder_close(stream: u64) {
    STREAMS.remove(stream);
}
