//! The renderer calls: a renderer is named by a nonzero integer, never a
//! pointer, and the device, the swapchain or offscreen target, the world
//! renderer, and the interface pass stay in Rust.
//!
//! A renderer draws one frame per [`voxel_renderer_draw`]: the world at the
//! render extent into the rectangle of the target that fits it, then the
//! interface draw data last handed over, then the frame is captured when asked
//! and presented. The interface calls take the renderer token first; their draw
//! data is uploaded when it is handed over and drawn by the next frame only.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. Variable-sized results come back through
//! caller-sized buffers: the call reports the full size and keeps the result
//! when it did not fit, so the caller can call again with a larger buffer.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_render::{Backdrop, DrawOutcome, FrameDraw, Renderer, UiDrawData, wgpu};

use super::buffer::Buffer;
use super::registry::Registry;
use super::render_frame::{RenderFrameC, frame_from_wire};
use super::window::window;

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// A result was written.
const STATUS_READY: i32 = 1;

/// The renderer could not be created; the message buffer says why.
const STATUS_CREATE_FAILED: i32 = 2;

/// A buffer is too small; the result is kept and the sizes needed are written.
const STATUS_BUFFER_TOO_SMALL: i32 = 4;

/// The call panicked and did nothing.
const STATUS_PANIC: i32 = 0xFF00;

/// The token names no live renderer, or no live window on creation.
const STATUS_NO_RENDERER: i32 = 0xFF01;

/// A required pointer argument was null.
const STATUS_NULL_ARGUMENT: i32 = 0xFF02;

/// Mirrors `RenderBridgeDraw`: what one frame draws.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DrawC {
    /// The world frame; null draws only the clear colour and the overlays.
    pub frame: *const RenderFrameC,
    /// RGBA colour the target is cleared to when the world fills all of it.
    pub clear: [f32; 4],
    /// Width of the window's drawable area in pixels.
    pub pixel_width: u32,
    /// Height of the window's drawable area in pixels.
    pub pixel_height: u32,
    /// One when the GPU zones and counters of this frame are wanted.
    pub profiled: u32,
    /// Zero.
    pub reserved: u32,
    /// The profile frame number the zones are filed under.
    pub profile_frame: u64,
}

/// Mirrors `RenderBridgeProfile`: the header of one profiled frame.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ProfileC {
    /// The profile frame number given to the draw.
    pub frame: u64,
    /// Zones in the profile.
    pub zone_count: u32,
    /// Counters in the profile.
    pub counter_count: u32,
}

/// Mirrors `RenderBridgeZone`: one GPU zone.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ZoneC {
    /// Offset of the name in the names buffer.
    pub name_offset: u32,
    /// Bytes of the name.
    pub name_length: u32,
    /// Index of the enclosing zone, or -1 at the top.
    pub parent: i32,
    /// Zero.
    pub reserved: u32,
    /// Milliseconds from the frame's first timestamp to the zone's start.
    pub begin_ms: f64,
    /// Milliseconds the zone lasted.
    pub duration_ms: f64,
}

/// Mirrors `RenderBridgeCounter`: one GPU counter.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CounterC {
    /// Offset of the name in the names buffer.
    pub name_offset: u32,
    /// Bytes of the name.
    pub name_length: u32,
    /// The value.
    pub value: f64,
}

const _: () = {
    assert!(size_of::<DrawC>() == 48);
    assert!(size_of::<ProfileC>() == 16);
    assert!(size_of::<ZoneC>() == 32);
    assert!(size_of::<CounterC>() == 16);
};

/// Every renderer.
static RENDERERS: Registry<Mutex<Renderer>> = Registry::new();

/// Draws one frame as `draw` describes. The status is the wire frame's when it
/// could not be read, in which case only the clear colour and the overlays are
/// drawn.
fn draw_frame(renderer: &mut Renderer, draw: &DrawC) -> i32 {
    let clear = wgpu::Color {
        r: f64::from(draw.clear[0]),
        g: f64::from(draw.clear[1]),
        b: f64::from(draw.clear[2]),
        a: f64::from(draw.clear[3]),
    };
    let pixels = (draw.pixel_width, draw.pixel_height);
    let profile = (draw.profiled != 0).then_some(draw.profile_frame);
    // SAFETY: the caller guarantees `frame` is null or a valid frame.
    let wire = unsafe { draw.frame.as_ref() };
    // SAFETY: the caller guarantees the arrays the frame points to.
    let converted = wire.map(|wire| unsafe { frame_from_wire(wire) });
    let (frame, status) = match converted {
        Some(Ok(frame)) => (Some(frame), STATUS_OK),
        Some(Err(error)) => (None, error.status()),
        None => (None, STATUS_OK),
    };
    let mut request = match &frame {
        Some(frame) => FrameDraw::world(frame, pixels),
        None => FrameDraw::clear(clear, pixels),
    }
    .on(Backdrop::Clear(clear));
    if let Some(number) = profile {
        request = request.profiled(number);
    }
    match renderer.draw(&request) {
        DrawOutcome::Drawn => status,
        DrawOutcome::Skipped => STATUS_OK,
    }
}

/// Runs `action` on the renderer a token names and returns its status; the
/// panic status when the action panics and the no-renderer status when there is
/// none.
fn with_renderer(token: u64, action: impl FnOnce(&mut Renderer) -> i32) -> i32 {
    let Some(entry) = RENDERERS.get(token) else {
        return STATUS_NO_RENDERER;
    };
    let mut renderer = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut renderer))).unwrap_or(STATUS_PANIC)
}

/// Stores a renderer built by `build` and writes its token, or writes why it
/// failed to `message`.
///
/// # Safety
///
/// `token` and `message` must be null or valid, and `message.data` writable for
/// its capacity.
unsafe fn create(
    token: *mut u64,
    message: *mut Buffer,
    build: impl FnOnce() -> Result<Renderer, String>,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(token), Some(message)) = (unsafe { token.as_mut() }, unsafe { message.as_mut() })
    else {
        return STATUS_NULL_ARGUMENT;
    };
    match catch_unwind(AssertUnwindSafe(build)) {
        Ok(Ok(renderer)) => {
            *token = RENDERERS.insert(Mutex::new(renderer));
            STATUS_OK
        }
        Ok(Err(reason)) => {
            // SAFETY: the caller guarantees `message` is writable for its capacity.
            unsafe { message.fill(reason.as_bytes()) };
            STATUS_CREATE_FAILED
        }
        Err(_) => STATUS_PANIC,
    }
}

/// Creates a renderer presenting to the window `window_token` names, whose
/// drawable area is `width` by `height` pixels, and writes its token.
///
/// # Safety
///
/// `token` and `message` must be valid, and `message.data` writable for its
/// capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_create_window(
    window_token: u64,
    width: u32,
    height: u32,
    token: *mut u64,
    message: *mut Buffer,
) -> i32 {
    let Some(target) = window(window_token) else {
        return STATUS_NO_RENDERER;
    };
    // SAFETY: forwarded from the caller's guarantee.
    unsafe {
        create(token, message, || {
            Renderer::for_window(target, width, height).map_err(|e| e.to_string())
        })
    }
}

/// Creates a renderer drawing into a `width` by `height` offscreen image, with
/// no window, and writes its token.
///
/// # Safety
///
/// `token` and `message` must be valid, and `message.data` writable for its
/// capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_create_headless(
    width: u32,
    height: u32,
    token: *mut u64,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: forwarded from the caller's guarantee.
    unsafe {
        create(token, message, || {
            Renderer::headless(width, height).map_err(|e| e.to_string())
        })
    }
}

/// Destroys a renderer after the GPU has finished its work.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_destroy(token: u64) {
    RENDERERS.remove(token);
}

/// Selects vsync for a window's swapchain; ignored when headless.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_set_vsync(token: u64, enabled: u32) -> i32 {
    with_renderer(token, |renderer| {
        renderer.set_vsync(enabled != 0);
        STATUS_OK
    })
}

/// Sets the resolution the world is rendered at in a window; zero follows the
/// swapchain. Ignored when headless.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_set_render_extent(token: u64, width: u32, height: u32) -> i32 {
    with_renderer(token, |renderer| {
        renderer.set_render_extent(width, height);
        STATUS_OK
    })
}

/// Configures the swapchain again before the next frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_request_resize(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        renderer.request_resize();
        STATUS_OK
    })
}

/// Reads the next drawn frame back.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_request_capture(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        renderer.request_capture();
        STATUS_OK
    })
}

/// Returns 1 while a capture is requested and not yet drawn, else 0.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_capture_pending(token: u64) -> u32 {
    let pending = with_renderer(token, |renderer| i32::from(renderer.capture_pending()));
    u32::from(pending == 1)
}

/// Takes the captured frame: writes its size and its RGBA8 pixels and returns
/// 1, or returns 0 when none is ready. A frame that could not be read back has
/// a zero size. When `pixels` is too small the frame is kept, its size and
/// `pixels.length` are written and the buffer-too-small status returned.
///
/// # Safety
///
/// `width` and `height` must be valid, `pixels` valid and `pixels.data`
/// writable for its capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_take_capture(
    token: u64,
    width: *mut u32,
    height: *mut u32,
    pixels: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(width), Some(height), Some(pixels)) = (
        unsafe { width.as_mut() },
        unsafe { height.as_mut() },
        unsafe { pixels.as_mut() },
    ) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(token, |renderer| {
        let Some(capture) = renderer.capture() else {
            return STATUS_OK;
        };
        *width = capture.width;
        *height = capture.height;
        // SAFETY: the caller guarantees `pixels` is writable for its capacity.
        if !unsafe { pixels.fill(&capture.pixels) } {
            return STATUS_BUFFER_TOO_SMALL;
        }
        drop(renderer.take_capture());
        STATUS_READY
    })
}

/// Draws one frame as `draw` describes. A window with no area, or a swapchain
/// that is out of date, skips the frame and succeeds.
///
/// # Safety
///
/// `draw` must be valid, and its frame null or a frame whose pointers satisfy
/// the render frame contract for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_draw(token: u64, draw: *const DrawC) -> i32 {
    // SAFETY: the caller guarantees `draw` is valid.
    let Some(draw) = (unsafe { draw.as_ref() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(token, |renderer| draw_frame(renderer, draw))
}

/// Waits for every profiled frame still in flight and keeps its profile to be
/// taken.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_finish_profile(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        renderer.finish_profile();
        STATUS_OK
    })
}

/// Writes the bytes the device's allocations use and the bytes its memory
/// blocks reserve, and returns 1; returns 0 when the backend does not report
/// them.
///
/// # Safety
///
/// `allocated` and `reserved` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_memory(
    token: u64,
    allocated: *mut u64,
    reserved: *mut u64,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(allocated), Some(reserved)) =
        (unsafe { allocated.as_mut() }, unsafe { reserved.as_mut() })
    else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(token, |renderer| match renderer.gpu().memory_usage() {
        Some((used, blocks)) => {
            *allocated = used;
            *reserved = blocks;
            STATUS_READY
        }
        None => STATUS_OK,
    })
}

/// Copies as much of `source` as fits into a caller array.
///
/// # Safety
///
/// When `capacity` is not zero, `target` must be valid for writes of
/// `capacity` values.
unsafe fn write_items<T: Copy>(source: &[T], target: *mut T, capacity: u32) {
    let copied = source.len().min(capacity as usize);
    if copied > 0 && !target.is_null() {
        // SAFETY: guaranteed by the caller.
        let out = unsafe { slice::from_raw_parts_mut(target, copied) };
        out.copy_from_slice(source.get(..copied).unwrap_or_default());
    }
}

/// Takes the oldest profile read back: writes its header, zones, counters and
/// the names they point into, and returns 1; returns 0 when there is none.
/// When an array or the names buffer is too small, the profile is kept, the
/// header and `names.length` give the sizes needed and the buffer-too-small
/// status is returned.
///
/// # Safety
///
/// `out` and `names` must be valid, `names.data` writable for its capacity,
/// and `zones` and `counters` valid for writes of their capacities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_renderer_take_profile(
    token: u64,
    out: *mut ProfileC,
    zones: *mut ZoneC,
    zone_capacity: u32,
    counters: *mut CounterC,
    counter_capacity: u32,
    names: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(out), Some(names)) = (unsafe { out.as_mut() }, unsafe { names.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(token, |renderer| {
        let Some(profile) = renderer.profile() else {
            return STATUS_OK;
        };
        let mut text: Vec<u8> = Vec::new();
        let mut name = |value: &str| {
            let offset = text.len() as u32;
            text.extend_from_slice(value.as_bytes());
            (offset, value.len() as u32)
        };
        let zone_records: Vec<ZoneC> = profile
            .zones
            .iter()
            .map(|zone| {
                let (name_offset, name_length) = name(zone.name);
                ZoneC {
                    name_offset,
                    name_length,
                    parent: zone
                        .parent
                        .and_then(|parent| i32::try_from(parent).ok())
                        .unwrap_or(-1),
                    reserved: 0,
                    begin_ms: zone.begin_ms,
                    duration_ms: zone.duration_ms,
                }
            })
            .collect();
        let counter_records: Vec<CounterC> = profile
            .counters
            .iter()
            .map(|counter| {
                let (name_offset, name_length) = name(counter.name);
                CounterC {
                    name_offset,
                    name_length,
                    value: counter.value,
                }
            })
            .collect();
        *out = ProfileC {
            frame: profile.frame,
            zone_count: zone_records.len() as u32,
            counter_count: counter_records.len() as u32,
        };
        // SAFETY: the caller guarantees `names` is writable for its capacity.
        let names_fit = unsafe { names.fill(&text) };
        if !names_fit
            || zone_records.len() > zone_capacity as usize
            || counter_records.len() > counter_capacity as usize
        {
            return STATUS_BUFFER_TOO_SMALL;
        }
        // SAFETY: the caller guarantees the arrays for their capacities.
        unsafe {
            write_items(&zone_records, zones, zone_capacity);
            write_items(&counter_records, counters, counter_capacity);
        }
        drop(renderer.take_profile());
        STATUS_READY
    })
}

/// Hands the renderer the interface a tree recorded: its atlas when that changed
/// and its vertices, indices and commands, which the next frame draws over the
/// world. The status is zero on success.
pub(super) fn present_interface(
    token: u64,
    size: (u32, u32),
    atlas: Option<(u32, &[u8])>,
    vertices: &[voxel_ui::drawlist::Vertex],
    indices: &[u32],
    commands: &[voxel_ui::drawlist::Command],
) -> i32 {
    let vertices: Vec<voxel_render::UiVertex> = vertices
        .iter()
        .map(|vertex| voxel_render::UiVertex {
            position: vertex.position,
            uv: vertex.uv,
            rect_center: vertex.rect_center,
            rect_half: vertex.rect_half,
            color: vertex.color,
            radii: vertex.radii,
            stroke: vertex.stroke,
            border_color: vertex.border_color,
            mode: vertex.mode,
        })
        .collect();
    let commands: Vec<voxel_render::UiCommand> = commands
        .iter()
        .map(|command| voxel_render::UiCommand {
            first_index: command.first_index,
            index_count: command.index_count,
            clip: command.clip,
            texture: command.texture,
        })
        .collect();
    with_renderer(token, |renderer| {
        if let Some((extent, pixels)) = atlas {
            renderer.set_ui_atlas(extent, extent, pixels);
        }
        renderer.prepare_ui(
            size,
            &UiDrawData {
                vertices: &vertices,
                indices,
                commands: &commands,
            },
        );
        STATUS_OK
    })
}
