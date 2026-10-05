//! The engine loop's own calls: the run options of a command line, and a frame
//! clock named by a token.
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

use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_core::{FrameClock, StepMode, parse_run_options};

use super::buffer::Buffer;
use super::registry::Registry;
use super::wire::{Reader, Writer};

/// Every frame clock.
static CLOCKS: Registry<Mutex<FrameClock>> = Registry::new();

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

/// A frame's timing as C++ lays it out.
#[repr(C)]
pub struct FrameTimingC {
    /// Seconds since the previous frame.
    delta_seconds: f32,
    /// Alignment of the elapsed time.
    padding: u32,
    /// Seconds since the first frame.
    elapsed_seconds: f64,
    /// Frames before this one.
    frame_index: u64,
}

/// The fixed steps a frame owes as C++ lays them out.
#[repr(C)]
pub struct StepPlanC {
    /// Fixed steps to run.
    steps: u32,
    /// Single steps consumed.
    consumed_single_steps: u32,
    /// How far between steps the frame is.
    alpha: f32,
    /// Alignment of the struct.
    padding: u32,
}

const _: () = assert!(size_of::<FrameTimingC>() == 24);
const _: () = assert!(size_of::<StepPlanC>() == 16);

/// Starts a frame clock; `fixed` makes every frame a fixed delta.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_frame_clock_create(fixed: u32) -> u64 {
    CLOCKS.insert(Mutex::new(FrameClock::new(fixed != 0)))
}

/// Drops a frame clock.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_frame_clock_destroy(clock: u64) {
    CLOCKS.remove(clock);
}

/// Begins a frame and writes its timing.
///
/// # Safety
///
/// `out` must be valid for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_frame_clock_begin_frame(clock: u64, out: *mut FrameTimingC) {
    let Some(entry) = CLOCKS.get(clock) else {
        return;
    };
    let timing = entry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .begin_frame();
    // SAFETY: the caller guarantees `out` is valid for a write.
    unsafe {
        out.write(FrameTimingC {
            delta_seconds: timing.delta_seconds,
            padding: 0,
            elapsed_seconds: timing.elapsed_seconds,
            frame_index: timing.frame_index,
        });
    }
}

/// Frames begun so far.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_frame_clock_frames(clock: u64) -> u64 {
    CLOCKS.get(clock).map_or(0, |entry| {
        entry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .frames()
    })
}

/// Decides how many fixed steps a frame owes. `mode` is 0 for idle, 1 for
/// paused with `single_steps` requested and 2 for running.
///
/// # Safety
///
/// `out` must be valid for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_frame_clock_plan_steps(
    clock: u64,
    delta_seconds: f32,
    step: f32,
    max_steps: u32,
    mode: u32,
    single_steps: u32,
    out: *mut StepPlanC,
) {
    let Some(entry) = CLOCKS.get(clock) else {
        return;
    };
    let mode = match mode {
        0 => StepMode::Idle,
        1 => StepMode::Paused { single_steps },
        _ => StepMode::Running,
    };
    let plan = entry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .plan_steps(delta_seconds, step, max_steps, mode);
    // SAFETY: the caller guarantees `out` is valid for a write.
    unsafe {
        out.write(StepPlanC {
            steps: plan.steps,
            consumed_single_steps: plan.consumed_single_steps,
            alpha: plan.alpha,
            padding: 0,
        });
    }
}
