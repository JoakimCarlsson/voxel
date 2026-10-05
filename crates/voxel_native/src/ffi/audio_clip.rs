//! The stateless audio calls on clips: reading WAV data, synthesising tones,
//! choosing a loading policy, and selecting an entry of a resource.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::path::PathBuf;
use std::slice;

use voxel_audio::{Selector, Stream, Tone, WavStream};

use super::audio_types::{ClipInfoC, policy_code, policy_of};
use super::audio_world::ResourceShapeC;
use super::buffer::Buffer;

/// The status of a call that worked.
const OK: i32 = 0;

/// The status of a call that failed with a message.
const FAILED: i32 = 2;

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

/// Writes a failure message and returns the failure status.
///
/// # Safety
///
/// `message` must be a valid buffer.
unsafe fn failure(message: *mut Buffer, error: &voxel_audio::Error) -> i32 {
    // SAFETY: the caller guarantees `message` is a valid buffer.
    unsafe { (*message).fill(error.message().as_bytes()) };
    FAILED
}

/// Reads the shape of a WAV file from its bytes.
///
/// # Safety
///
/// `data` must be readable for `length` bytes, `info` writable and `message`
/// a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_wav_probe(
    data: *const u8,
    length: usize,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the input.
    match voxel_audio::probe_wav(unsafe { bytes(data, length) }) {
        Ok(shape) => {
            // SAFETY: the caller guarantees `info` is writable.
            unsafe { info.write(shape.into()) };
            OK
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { failure(message, &error) },
    }
}

/// Decodes a WAV file into interleaved floats. `count` receives the number of
/// samples; they are written when `capacity` allows.
///
/// # Safety
///
/// `data` must be readable for `length` bytes, `samples` writable for
/// `capacity` floats, `count` and `info` writable and `message` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_wav_decode(
    data: *const u8,
    length: usize,
    samples: *mut f32,
    capacity: usize,
    count: *mut usize,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the input.
    match voxel_audio::decode_wav(unsafe { bytes(data, length) }) {
        Ok(clip) => {
            let all = clip.samples();
            let copied = all.len().min(capacity);
            if copied > 0 && !samples.is_null() {
                // SAFETY: the caller guarantees `samples` is writable for
                // `capacity` floats and `copied` is at most that.
                unsafe { slice::from_raw_parts_mut(samples, copied) }
                    .copy_from_slice(all.get(..copied).unwrap_or_default());
            }
            // SAFETY: the caller guarantees both outputs are writable.
            unsafe {
                count.write(all.len());
                info.write((*clip.info()).into());
            }
            OK
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { failure(message, &error) },
    }
}

/// Reads the shape of a WAV file on disk.
///
/// # Safety
///
/// `path` must be readable for `length` bytes, `info` writable and `message`
/// a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_wav_stream_info(
    path: *const u8,
    length: usize,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the path.
    let path = PathBuf::from(String::from_utf8_lossy(unsafe { bytes(path, length) }).into_owned());
    match WavStream::open(&path) {
        Ok(stream) => {
            // SAFETY: the caller guarantees `info` is writable.
            unsafe { info.write((*stream.info()).into()) };
            OK
        }
        // SAFETY: the caller guarantees `message` is a valid buffer.
        Err(error) => unsafe { failure(message, &error) },
    }
}

/// A tone to synthesise.
#[repr(C)]
pub struct ToneC {
    /// Frequency in hertz.
    frequency_hz: f32,
    /// Samples per frame.
    channels: u32,
    /// Frames per second.
    sample_rate: u32,
    /// Duration in seconds.
    seconds: f64,
}

impl From<&ToneC> for Tone {
    /// Reads a tone from its C layout.
    fn from(value: &ToneC) -> Self {
        Self {
            frequency_hz: value.frequency_hz,
            seconds: value.seconds,
            sample_rate: value.sample_rate,
            channels: value.channels,
        }
    }
}

/// Synthesises a tone. `count` receives the number of samples; they are written
/// when `capacity` allows.
///
/// # Safety
///
/// `tone` must be valid, `samples` writable for `capacity` floats, and `count`
/// and `info` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_tone(
    tone: *const ToneC,
    samples: *mut f32,
    capacity: usize,
    count: *mut usize,
    info: *mut ClipInfoC,
) {
    // SAFETY: the caller guarantees `tone` is valid.
    let clip = voxel_audio::tone(&Tone::from(unsafe { &*tone }));
    let all = clip.samples();
    let copied = all.len().min(capacity);
    if copied > 0 && !samples.is_null() {
        // SAFETY: the caller guarantees `samples` is writable for `capacity`
        // floats and `copied` is at most that.
        unsafe { slice::from_raw_parts_mut(samples, copied) }
            .copy_from_slice(all.get(..copied).unwrap_or_default());
    }
    // SAFETY: the caller guarantees both outputs are writable.
    unsafe {
        count.write(all.len());
        info.write((*clip.info()).into());
    }
}

/// The policy a clip is loaded with.
///
/// # Safety
///
/// `info` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_resolved_stream_policy(
    requested: u32,
    info: *const ClipInfoC,
) -> u32 {
    // SAFETY: the caller guarantees `info` is valid.
    let shape = unsafe { (*info).into() };
    policy_code(voxel_audio::resolved_stream_policy(
        policy_of(requested),
        &shape,
    ))
}

/// The state of a selector, with caller-owned history buffers.
#[repr(C)]
pub struct SelectorC {
    /// The random generator state.
    state: u64,
    /// The next entry of a sequential resource.
    cursor: u64,
    /// The recent entries.
    recent: *mut u64,
    /// How many are held.
    recent_length: usize,
    /// How many can be held.
    recent_capacity: usize,
    /// The shuffle bag.
    bag: *mut u64,
    /// How many are held.
    bag_length: usize,
    /// How many can be held.
    bag_capacity: usize,
}

/// The entry chosen and its variation.
#[repr(C)]
pub struct SelectionC {
    /// The entry index.
    entry: u64,
    /// The gain; negative when nothing was selected.
    gain: f32,
    /// The pitch ratio.
    pitch: f32,
}

/// Reads a history buffer.
///
/// # Safety
///
/// `pointer` must be readable for `length` values when `length` is not zero.
unsafe fn history(pointer: *const u64, length: usize) -> Vec<usize> {
    if pointer.is_null() || length == 0 {
        return Vec::new();
    }
    // SAFETY: guaranteed by the caller.
    unsafe { slice::from_raw_parts(pointer, length) }
        .iter()
        .map(|&entry| entry as usize)
        .collect()
}

/// Writes a history buffer, keeping what fits, and returns the length kept.
///
/// # Safety
///
/// `pointer` must be writable for `capacity` values when `capacity` is not zero.
unsafe fn store_history(values: &[usize], pointer: *mut u64, capacity: usize) -> usize {
    let kept = values.len().min(capacity);
    if kept > 0 && !pointer.is_null() {
        // SAFETY: guaranteed by the caller.
        let target = unsafe { slice::from_raw_parts_mut(pointer, kept) };
        for (slot, &entry) in target.iter_mut().zip(values) {
            *slot = entry as u64;
        }
    }
    kept
}

/// Chooses an entry of a resource, updating the selector's state and history.
///
/// # Safety
///
/// `selector` must be valid with history buffers of the lengths and capacities
/// it names, `shape` valid with readable entries, and `selection` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_select(
    selector: *mut SelectorC,
    shape: *const ResourceShapeC,
    selection: *mut SelectionC,
) {
    // SAFETY: the caller guarantees all three pointers and the buffers.
    unsafe {
        let selector = &mut *selector;
        let mut state = Selector {
            state: selector.state,
            cursor: selector.cursor as usize,
            recent: history(selector.recent, selector.recent_length),
            bag: history(selector.bag, selector.bag_length),
        };
        let chosen = state.select(&(*shape).read());
        selector.state = state.state;
        selector.cursor = state.cursor as u64;
        selector.recent_length =
            store_history(&state.recent, selector.recent, selector.recent_capacity);
        selector.bag_length = store_history(&state.bag, selector.bag, selector.bag_capacity);
        selection.write(SelectionC {
            entry: chosen.entry as u64,
            gain: chosen.gain,
            pitch: chosen.pitch,
        });
    }
}

/// The sizes of the C structs, asserted against `sizeof` in
/// `engine/audio/audio_bridge.hpp`.
const _: () = {
    assert!(size_of::<ToneC>() == 24);
    assert!(size_of::<SelectorC>() == 64);
    assert!(size_of::<SelectionC>() == 16);
};
