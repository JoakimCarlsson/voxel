//! The renderer calls: a renderer is named by a nonzero integer, never a
//! pointer, and the device, the swapchain or offscreen target, the world
//! renderer, the interface pass and the Dear ImGui pass stay in Rust.
//!
//! A renderer draws one frame per [`voxel_renderer_draw`]: the world at the
//! render extent into the rectangle of the target that fits it, then the
//! interface and the Dear ImGui draw data last handed over, then the frame is
//! captured when asked and presented. The interface and Dear ImGui calls take
//! the renderer token first; their draw data is uploaded when it is handed over
//! and drawn by the next frame only.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. Variable-sized results come back through
//! caller-sized buffers: the call reports the full size and keeps the result
//! when it did not fit, so the caller can call again with a larger buffer.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Arc, Mutex, PoisonError};

use voxel_render::{
    Gpu, GpuProfile, ImguiPass, OFFSCREEN_FORMAT, OffscreenTarget, Output, PresentRect, Surface,
    TextureBlock, UiPass, WorldRenderer, clear_view, draw_overlays, read_texture_rgba8, wgpu,
};
use voxel_window::Window;

use super::buffer::Buffer;
use super::registry::Registry;
use super::render_frame::{RenderFrameC, frame_from_wire};
use super::ui_wire::{
    ImguiFrameC, UiFrameC, bytes, imgui_texture_format, with_imgui_frame, with_ui_frame,
};
use super::window::window;

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// A result was written.
const STATUS_READY: i32 = 1;

/// The renderer could not be created; the message buffer says why.
const STATUS_CREATE_FAILED: i32 = 2;

/// The request was refused: a texture that does not fit, an unknown format or
/// draw data that cannot be read.
const STATUS_REFUSED: i32 = 3;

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

/// What a renderer draws into.
enum Target {
    /// A window's swapchain; the window is kept alive while it is presented to.
    Window {
        /// The swapchain.
        surface: Surface,
        /// The window the surface was made for.
        _window: Arc<Window>,
    },
    /// An offscreen image, when headless.
    Offscreen(OffscreenTarget),
}

/// A captured frame.
struct Capture {
    /// Width in pixels.
    width: u32,
    /// Height in pixels.
    height: u32,
    /// Tightly packed RGBA8.
    pixels: Vec<u8>,
}

/// A renderer and the state its calls share between frames.
struct Renderer {
    /// The device.
    gpu: Gpu,
    /// Where frames go.
    target: Target,
    /// The world passes.
    world: WorldRenderer,
    /// The control tree's pass.
    ui: UiPass,
    /// The Dear ImGui pass.
    imgui: ImguiPass,
    /// The requested render resolution; zero follows the target.
    render_extent: (u32, u32),
    /// Whether the swapchain is to be configured again before the next frame.
    resize_requested: bool,
    /// Whether the next drawn frame is to be read back.
    capture_requested: bool,
    /// The frame read back, until it is taken.
    capture: Option<Capture>,
    /// Whether interface draw data was handed over since the last frame.
    ui_ready: bool,
    /// Whether Dear ImGui draw data was handed over since the last frame.
    imgui_ready: bool,
    /// Profiles read back and not yet taken, oldest first.
    profiles: VecDeque<GpuProfile>,
}

/// Every renderer.
static RENDERERS: Registry<Mutex<Renderer>> = Registry::new();

impl Renderer {
    /// Builds the passes for a device and its target.
    fn new(gpu: Gpu, target: Target) -> Self {
        let format = match &target {
            Target::Window { surface, .. } => surface.format(),
            Target::Offscreen(_) => OFFSCREEN_FORMAT,
        };
        Self {
            world: WorldRenderer::new(&gpu, format),
            ui: UiPass::new(&gpu, format),
            imgui: ImguiPass::new(&gpu, format),
            gpu,
            target,
            render_extent: (0, 0),
            resize_requested: false,
            capture_requested: false,
            capture: None,
            ui_ready: false,
            imgui_ready: false,
            profiles: VecDeque::new(),
        }
    }

    /// The size of the target, after configuring the swapchain for a window
    /// of `pixels` when it was asked for or the size changed. `None` when the
    /// window has no area to draw into.
    fn prepare_target(&mut self, pixels: (u32, u32)) -> Option<(u32, u32)> {
        match &mut self.target {
            Target::Window { surface, .. } => {
                if pixels.0 == 0 || pixels.1 == 0 {
                    return None;
                }
                if self.resize_requested || surface.size() != pixels {
                    surface.resize(&self.gpu, pixels.0, pixels.1);
                    self.resize_requested = false;
                }
                Some(surface.size())
            }
            Target::Offscreen(target) => Some(target.size()),
        }
    }

    /// The resolution the world is rendered at in a target of `size`: the
    /// requested one in a window, else the target's own.
    fn effective_extent(&self, size: (u32, u32)) -> (u32, u32) {
        match self.target {
            Target::Window { .. } if self.render_extent.0 > 0 && self.render_extent.1 > 0 => {
                self.render_extent
            }
            _ => size,
        }
    }

    /// Draws one frame: the world, the overlays, the capture and the present,
    /// after waiting for the GPU to finish the frame before, so one frame is
    /// in flight.
    fn draw(&mut self, draw: &DrawC) -> i32 {
        let Some(size) = self.prepare_target((draw.pixel_width, draw.pixel_height)) else {
            return STATUS_OK;
        };
        self.gpu.wait_idle();
        let profiled = draw.profiled != 0;
        if profiled {
            self.profiles.extend(self.world.finish_profile(&self.gpu));
        }
        let surface_frame = match &mut self.target {
            Target::Window { surface, .. } => match surface.acquire(&self.gpu) {
                Some(frame) => Some(frame),
                None => return STATUS_OK,
            },
            Target::Offscreen(_) => None,
        };
        if surface_frame
            .as_ref()
            .is_some_and(|frame| frame.suboptimal())
        {
            self.resize_requested = true;
        }
        let view = match (&surface_frame, &self.target) {
            (Some(frame), _) => frame.view().clone(),
            (None, Target::Offscreen(target)) => target.view().clone(),
            (None, Target::Window { .. }) => return STATUS_OK,
        };
        let status = self.record(draw, &view, size, profiled);
        if self.capture_requested {
            self.capture_requested = false;
            let pixels = match (&surface_frame, &self.target) {
                (Some(frame), Target::Window { surface, .. }) if surface.can_capture() => {
                    read_texture_rgba8(&self.gpu, frame.texture()).ok()
                }
                (None, Target::Offscreen(target)) => target.read_rgba8(&self.gpu).ok(),
                _ => None,
            };
            self.capture = Some(match pixels {
                Some(pixels) => Capture {
                    width: size.0,
                    height: size.1,
                    pixels,
                },
                None => Capture {
                    width: 0,
                    height: 0,
                    pixels: Vec::new(),
                },
            });
        }
        if let (Some(frame), Target::Window { surface, .. }) = (surface_frame, &self.target) {
            surface.present(&self.gpu, frame);
        }
        status
    }

    /// Records the world into `view`, which is `size` pixels, then the
    /// overlays handed over since the last frame.
    fn record(
        &mut self,
        draw: &DrawC,
        view: &wgpu::TextureView,
        size: (u32, u32),
        profiled: bool,
    ) -> i32 {
        let extent = self.effective_extent(size);
        let rect = PresentRect::fitted(size, extent);
        let scaled = extent != size;
        let clear = if scaled {
            wgpu::Color::BLACK
        } else {
            wgpu::Color {
                r: f64::from(draw.clear[0]),
                g: f64::from(draw.clear[1]),
                b: f64::from(draw.clear[2]),
                a: f64::from(draw.clear[3]),
            }
        };
        let mut status = STATUS_OK;
        // SAFETY: the caller guarantees `frame` is null or a valid frame.
        match unsafe { draw.frame.as_ref() } {
            Some(wire) => {
                // SAFETY: the caller guarantees the arrays the frame points to.
                match unsafe { frame_from_wire(wire) } {
                    Ok(frame) => {
                        let mut output = Output::new(view, size).placed(rect).cleared_to(clear);
                        if profiled {
                            output = output.profiled(draw.profile_frame);
                        }
                        self.world.render_to(&self.gpu, &frame, output);
                    }
                    Err(error) => {
                        status = error.status();
                        self.clear(view, clear);
                    }
                }
            }
            None => self.clear(view, clear),
        }
        self.record_overlays(view);
        status
    }

    /// Clears `view` to `color`.
    fn clear(&self, view: &wgpu::TextureView, color: wgpu::Color) {
        clear_view(&self.gpu, view, color);
    }

    /// Draws the interface and then Dear ImGui over `view`, each only when its
    /// draw data was handed over since the last frame.
    fn record_overlays(&mut self, view: &wgpu::TextureView) {
        let ui = std::mem::take(&mut self.ui_ready).then_some(&self.ui);
        let imgui = std::mem::take(&mut self.imgui_ready).then_some(&self.imgui);
        draw_overlays(&self.gpu, view, ui, imgui);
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
            let (gpu, surface) =
                Gpu::for_window(Arc::clone(&target), width, height).map_err(|e| e.to_string())?;
            Ok(Renderer::new(
                gpu,
                Target::Window {
                    surface,
                    _window: target,
                },
            ))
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
            let gpu = Gpu::headless().map_err(|e| e.to_string())?;
            let target = OffscreenTarget::new(&gpu, width, height);
            Ok(Renderer::new(gpu, Target::Offscreen(target)))
        })
    }
}

/// Destroys a renderer after the GPU has finished its work.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_destroy(token: u64) {
    let _ = with_renderer(token, |renderer| {
        renderer.gpu.wait_idle();
        STATUS_OK
    });
    RENDERERS.remove(token);
}

/// Selects vsync for a window's swapchain; ignored when headless.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_set_vsync(token: u64, enabled: u32) -> i32 {
    with_renderer(token, |renderer| {
        if let Target::Window { surface, .. } = &mut renderer.target {
            surface.set_vsync(&renderer.gpu, enabled != 0);
        }
        STATUS_OK
    })
}

/// Sets the resolution the world is rendered at in a window; zero follows the
/// swapchain. Ignored when headless.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_set_render_extent(token: u64, width: u32, height: u32) -> i32 {
    with_renderer(token, |renderer| {
        renderer.render_extent = (width, height);
        STATUS_OK
    })
}

/// Configures the swapchain again before the next frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_request_resize(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        renderer.resize_requested = true;
        STATUS_OK
    })
}

/// Reads the next drawn frame back.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_request_capture(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        renderer.capture_requested = true;
        STATUS_OK
    })
}

/// Returns 1 while a capture is requested and not yet drawn, else 0.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_capture_pending(token: u64) -> u32 {
    let pending = with_renderer(token, |renderer| i32::from(renderer.capture_requested));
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
        let Some(capture) = &renderer.capture else {
            return STATUS_OK;
        };
        *width = capture.width;
        *height = capture.height;
        // SAFETY: the caller guarantees `pixels` is writable for its capacity.
        if !unsafe { pixels.fill(&capture.pixels) } {
            return STATUS_BUFFER_TOO_SMALL;
        }
        renderer.capture = None;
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
    with_renderer(token, |renderer| renderer.draw(draw))
}

/// Waits for every profiled frame still in flight and keeps its profile to be
/// taken.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_renderer_finish_profile(token: u64) -> i32 {
    with_renderer(token, |renderer| {
        let finished = renderer.world.finish_profile(&renderer.gpu);
        renderer.profiles.extend(finished);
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
    with_renderer(token, |renderer| match renderer.gpu.memory_usage() {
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
        let Some(profile) = renderer.profiles.front() else {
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
        renderer.profiles.pop_front();
        STATUS_READY
    })
}

/// Replaces the font atlas of the interface pass with a `width` by `height`
/// RGBA image of `length` bytes.
///
/// # Safety
///
/// `pixels` must be null or readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_ui_set_atlas(
    renderer: u64,
    width: u32,
    height: u32,
    pixels: *const u8,
    length: u64,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let rgba = unsafe { bytes(pixels, length) };
    with_renderer(renderer, |renderer| {
        if renderer.ui.set_atlas(&renderer.gpu, width, height, rgba) {
            STATUS_OK
        } else {
            STATUS_REFUSED
        }
    })
}

/// Uploads an RGBA image as an interface texture and writes its nonzero id.
///
/// # Safety
///
/// `pixels` must be null or readable for `length` bytes, and `id` valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_ui_create_texture(
    renderer: u64,
    width: u32,
    height: u32,
    pixels: *const u8,
    length: u64,
    id: *mut u64,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let (rgba, Some(id)) = (unsafe { bytes(pixels, length) }, unsafe { id.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(renderer, |renderer| {
        *id = renderer
            .ui
            .create_texture(&renderer.gpu, width, height, rgba);
        if *id == 0 { STATUS_REFUSED } else { STATUS_OK }
    })
}

/// Releases an interface texture; unknown ids are ignored.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_ui_destroy_texture(renderer: u64, id: u64) -> i32 {
    with_renderer(renderer, |renderer| {
        renderer.ui.destroy_texture(id);
        STATUS_OK
    })
}

/// Uploads the control tree's draw data, which the next frame draws over the
/// world.
///
/// # Safety
///
/// `frame` must be valid and its arrays readable for their counts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_ui_submit(renderer: u64, frame: *const UiFrameC) -> i32 {
    // SAFETY: the caller guarantees `frame` is valid.
    let Some(frame) = (unsafe { frame.as_ref() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(renderer, |renderer| {
        // SAFETY: the caller guarantees the arrays of `frame`.
        unsafe {
            with_ui_frame(frame, |size, data| {
                renderer.ui.prepare(&renderer.gpu, size, data);
            });
        }
        renderer.ui_ready = true;
        STATUS_OK
    })
}

/// Creates a Dear ImGui texture of `format` (0 RGBA32, 1 Alpha8) from all of
/// `pixels` and writes its nonzero id.
///
/// # Safety
///
/// `pixels` must be null or readable for `length` bytes, and `id` valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_imgui_create_texture(
    renderer: u64,
    width: u32,
    height: u32,
    format: u32,
    pixels: *const u8,
    length: u64,
    id: *mut u64,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let (texels, Some(id)) = (unsafe { bytes(pixels, length) }, unsafe { id.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Some(format) = imgui_texture_format(format) else {
        return STATUS_REFUSED;
    };
    with_renderer(renderer, |renderer| {
        *id = renderer
            .imgui
            .create_texture(&renderer.gpu, width, height, format, texels);
        if *id == 0 { STATUS_REFUSED } else { STATUS_OK }
    })
}

/// Writes the box at `x`, `y` of `width` by `height` texels of a Dear ImGui
/// texture from `pixels`, the whole texture's pixels in `format`.
///
/// # Safety
///
/// `pixels` must be null or readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_imgui_update_texture(
    renderer: u64,
    id: u64,
    format: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
    length: u64,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let texels = unsafe { bytes(pixels, length) };
    let Some(format) = imgui_texture_format(format) else {
        return STATUS_REFUSED;
    };
    let block = TextureBlock {
        x,
        y,
        width,
        height,
    };
    with_renderer(renderer, |renderer| {
        if renderer
            .imgui
            .update_texture(&renderer.gpu, id, format, block, texels)
        {
            STATUS_OK
        } else {
            STATUS_REFUSED
        }
    })
}

/// Releases a Dear ImGui texture; unknown ids are ignored.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_imgui_destroy_texture(renderer: u64, id: u64) -> i32 {
    with_renderer(renderer, |renderer| {
        renderer.imgui.destroy_texture(id);
        STATUS_OK
    })
}

/// Uploads a Dear ImGui frame's draw data, which the next frame draws over the
/// interface.
///
/// # Safety
///
/// `frame` must be valid and its lists and their arrays readable for their
/// counts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_imgui_submit(renderer: u64, frame: *const ImguiFrameC) -> i32 {
    // SAFETY: the caller guarantees `frame` is valid.
    let Some(frame) = (unsafe { frame.as_ref() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_renderer(renderer, |renderer| {
        // SAFETY: the caller guarantees the lists and arrays of `frame`.
        let prepared = unsafe {
            with_imgui_frame(frame, |size, data| {
                renderer.imgui.prepare(&renderer.gpu, size, data);
            })
        };
        if prepared.is_none() {
            return STATUS_REFUSED;
        }
        renderer.imgui_ready = true;
        STATUS_OK
    })
}
