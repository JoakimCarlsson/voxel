//! The engine loop's own calls: the run options of a command line, and the
//! frame loop, which calls back into the host for every phase that touches an
//! object the host owns.
//!
//! Run options come back as a byte stream: four length-prefixed paths (project
//! root, startup scene, screenshot, profile), then the `u64` values screenshot
//! frame, max frames, profile warmup and embed handle, the `i32` width and
//! height, and the booleans headless, vsync and fixed frame time, one byte
//! each.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use voxel_core::{Io, LoopConfig, LoopError, LoopHost, Op, parse_run_options, run_frame_loop};

use super::buffer::Buffer;
use super::wire::{Reader, Writer};

/// Parses a command line given as length-prefixed arguments (a `u32` count,
/// then each argument's length and bytes) into `out`. Returns zero when the
/// stream is malformed.
///
/// # Safety
///
/// `arguments` must be readable for `length` bytes and `out` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_run_options_parse(
    arguments: *const u8,
    length: usize,
    out: *mut Buffer,
) -> u32 {
    let bytes = if arguments.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: the caller guarantees `arguments` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(arguments, length) }
    };
    let Ok(encoded) = parse_stream(bytes) else {
        return 0;
    };
    // SAFETY: the caller guarantees `out` is a valid buffer.
    unsafe { (*out).fill(&encoded) };
    1
}

/// Decodes the arguments and encodes the options they select.
fn parse_stream(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = Reader::new(bytes);
    let count = input.count()?;
    let mut arguments = Vec::with_capacity(count);
    for _ in 0..count {
        arguments.push(input.bytes()?.to_vec());
    }
    let options = parse_run_options(&arguments);
    let mut out = Writer::default();
    out.bytes(&options.project_root)?;
    out.bytes(&options.startup_scene)?;
    out.bytes(&options.screenshot)?;
    out.bytes(&options.profile)?;
    out.u64(options.screenshot_frame);
    out.u64(options.max_frames);
    out.u64(options.profile_warmup);
    out.u64(options.embed_handle);
    out.i32(options.width);
    out.i32(options.height);
    out.bool(options.headless);
    out.bool(options.vsync);
    out.bool(options.fixed_frame_time);
    Ok(out.bytes)
}

/// The run of the frame loop as C++ lays it out.
#[repr(C)]
pub struct LoopConfigC {
    /// Frames rendered before the screenshot is requested.
    screenshot_frame: u64,
    /// Frames to run, 0 for no limit.
    max_frames: u64,
    /// Leading frames flagged as warmup.
    profile_warmup: u64,
    /// The window width, the size of a headless render.
    width: i32,
    /// The window height, the size of a headless render.
    height: i32,
    /// Nonzero when there is no window.
    headless: u32,
    /// Nonzero when every frame advances by a fixed delta.
    fixed_frame_time: u32,
    /// Nonzero when the scene's audio is submitted.
    audible: u32,
    /// Nonzero when a screenshot is wanted.
    screenshot: u32,
    /// Nonzero when the loop ends once the screenshot is written.
    quit_after_screenshot: u32,
    /// Alignment of the struct.
    padding: u32,
}

/// The call that performs one op, which returns nonzero when it failed.
type PerformC = unsafe extern "C" fn(user: *mut c_void, op: u32, io: *mut Io) -> i32;

/// The host of the frame loop as C++ lays it out.
#[repr(C)]
pub struct LoopHostC {
    /// Passed back to every call.
    user: *mut c_void,
    /// Performs one op.
    perform: PerformC,
}

const _: () = assert!(size_of::<LoopConfigC>() == 56);

/// The host behind a C callback.
struct CallbackHost<'a> {
    /// The callback table.
    host: &'a LoopHostC,
}

impl LoopHost for CallbackHost<'_> {
    /// Calls the host's callback.
    fn perform(&mut self, op: Op, io: &mut Io) -> Result<(), LoopError> {
        // SAFETY: the caller of `voxel_frame_loop_run` guarantees the callback
        // may be called with its `user` pointer and a valid `Io` for the run.
        let failed = unsafe { (self.host.perform)(self.host.user, op as u32, io) };
        if failed == 0 {
            Ok(())
        } else {
            Err(LoopError::Host)
        }
    }
}

/// Runs the frame loop against a host. Returns 0 when it finished, 1 when the
/// host failed an op and kept the reason, and 2 with `message` filled when the
/// loop failed itself.
///
/// # Safety
///
/// `config`, `host` and `message` must be valid, and `host`'s callback must be
/// callable with its `user` pointer until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_frame_loop_run(
    config: *const LoopConfigC,
    host: *const LoopHostC,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees `config` and `host` are valid.
    let (config, host) = unsafe { (&*config, &*host) };
    let settings = LoopConfig {
        headless: config.headless != 0,
        fixed_frame_time: config.fixed_frame_time != 0,
        audible: config.audible != 0,
        screenshot: config.screenshot != 0,
        screenshot_frame: config.screenshot_frame,
        quit_after_screenshot: config.quit_after_screenshot != 0,
        max_frames: config.max_frames,
        profile_warmup: config.profile_warmup,
        width: config.width,
        height: config.height,
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        run_frame_loop(&mut CallbackHost { host }, &settings)
    }))
    .unwrap_or_else(|_| Err(LoopError::Message("The frame loop panicked".to_owned())));
    match outcome {
        Ok(()) => 0,
        Err(LoopError::Host) => 1,
        Err(LoopError::Message(text)) => {
            // SAFETY: the caller guarantees `message` is a valid buffer.
            unsafe { (*message).fill(text.as_bytes()) };
            2
        }
    }
}
