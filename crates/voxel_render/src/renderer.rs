//! The renderer a Rust host drives directly: a device, the swapchain of a
//! window or an offscreen image, the world passes and the interface pass,
//! drawn one frame in flight.

use std::collections::VecDeque;
use std::sync::Arc;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::destination::{Backdrop, Output, PresentRect};
use crate::device::{Gpu, RenderError};
use crate::frame::{RenderFrame, VoxelMemory};
use crate::lines::DebugLines;
use crate::offscreen::{OFFSCREEN_FORMAT, OffscreenTarget, read_texture_rgba8};
use crate::overlay::{clear_view, draw_overlays};
use crate::surface::Surface;
use crate::ui_pass::{UiDrawData, UiPass};
use crate::world::{GpuProfile, RecordedFrame, WorldRenderer};

/// What a renderer draws into.
enum Target {
    /// A window's swapchain, which keeps the window alive.
    Window(Surface),
    /// An offscreen image, when headless.
    Offscreen(OffscreenTarget),
}

/// A frame read back from the target, tightly packed RGBA8. A frame that could
/// not be read back has a zero size and no pixels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8.
    pub pixels: Vec<u8>,
}

/// What one frame draws.
#[derive(Clone, Copy)]
pub struct FrameDraw<'a> {
    /// The world frame; none draws only the backdrop and the overlays.
    pub frame: Option<&'a RenderFrame<'a>>,
    /// What is under the world, and what a frame without a world leaves.
    pub backdrop: Backdrop,
    /// Where the world goes in the target; none fits the render extent to the
    /// target, centred, and clears the margins to black when it is scaled.
    pub placed: Option<PresentRect>,
    /// Lines drawn over the world.
    pub debug: Option<&'a DebugLines>,
    /// Width and height of the window's drawable area in pixels; ignored when
    /// the target is offscreen.
    pub pixels: (u32, u32),
    /// The profile frame number to file the GPU zones and counters under, when
    /// the frame is profiled.
    pub profile: Option<u64>,
}

impl<'a> FrameDraw<'a> {
    /// A draw of `frame` into a target whose drawable area is `pixels`, cleared
    /// to black first and unprofiled.
    pub fn world(frame: &'a RenderFrame<'a>, pixels: (u32, u32)) -> Self {
        Self {
            frame: Some(frame),
            ..Self::clear(wgpu::Color::BLACK, pixels)
        }
    }

    /// A draw with no world: the target cleared to `color`, then the overlays.
    pub fn clear(color: wgpu::Color, pixels: (u32, u32)) -> Self {
        Self {
            frame: None,
            backdrop: Backdrop::Clear(color),
            placed: None,
            debug: None,
            pixels,
            profile: None,
        }
    }

    /// The draw with the world in `rect` of the target.
    #[must_use]
    pub fn placed(mut self, rect: PresentRect) -> Self {
        self.placed = Some(rect);
        self
    }

    /// The draw with `lines` over the world.
    #[must_use]
    pub fn with_debug(mut self, lines: &'a DebugLines) -> Self {
        self.debug = Some(lines);
        self
    }

    /// The draw with the backdrop `backdrop`.
    #[must_use]
    pub fn on(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    /// The draw with its GPU zones filed under the profile frame `frame`.
    #[must_use]
    pub fn profiled(mut self, frame: u64) -> Self {
        self.profile = Some(frame);
        self
    }
}

/// What became of a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawOutcome {
    /// The frame was recorded, captured when asked, and presented.
    Drawn,
    /// The window has no area or the swapchain was out of date; nothing was
    /// drawn and the next frame tries again.
    Skipped,
}

/// A device, its target and the passes that draw into it.
pub struct Renderer {
    /// The device.
    gpu: Gpu,
    /// Where frames go.
    target: Target,
    /// The world passes.
    world: WorldRenderer,
    /// The control tree's pass.
    ui: UiPass,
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
    /// Profiles read back and not yet taken, oldest first.
    profiles: VecDeque<GpuProfile>,
}

impl Renderer {
    /// Creates a renderer presenting to `window`, whose drawable area is
    /// `width` by `height` physical pixels. The window is kept alive for as
    /// long as the renderer.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError`] when the surface, adapter or device cannot be created.
    pub fn for_window<W>(window: Arc<W>, width: u32, height: u32) -> Result<Self, RenderError>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let (gpu, surface) = Gpu::for_window(window, width, height)?;
        Ok(Self::new(gpu, Target::Window(surface)))
    }

    /// Creates a renderer drawing into a `width` by `height` offscreen image,
    /// with no window.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError`] when no adapter or device is available.
    pub fn headless(width: u32, height: u32) -> Result<Self, RenderError> {
        let gpu = Gpu::headless()?;
        let target = OffscreenTarget::new(&gpu, width, height);
        Ok(Self::new(gpu, Target::Offscreen(target)))
    }

    /// Builds the passes for a device and its target.
    fn new(gpu: Gpu, target: Target) -> Self {
        let format = match &target {
            Target::Window(surface) => surface.format(),
            Target::Offscreen(_) => OFFSCREEN_FORMAT,
        };
        Self {
            world: WorldRenderer::new(&gpu, format),
            ui: UiPass::new(&gpu, format),
            gpu,
            target,
            render_extent: (0, 0),
            resize_requested: false,
            capture_requested: false,
            capture: None,
            ui_ready: false,
            profiles: VecDeque::new(),
        }
    }

    /// The device, for resources the host makes itself.
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// The format of the target the passes draw into.
    pub fn target_format(&self) -> wgpu::TextureFormat {
        match &self.target {
            Target::Window(surface) => surface.format(),
            Target::Offscreen(_) => OFFSCREEN_FORMAT,
        }
    }

    /// The size of the target in pixels as last configured.
    pub fn target_size(&self) -> (u32, u32) {
        match &self.target {
            Target::Window(surface) => surface.size(),
            Target::Offscreen(target) => target.size(),
        }
    }

    /// Selects vsync for a window's swapchain; ignored when headless.
    pub fn set_vsync(&mut self, enabled: bool) {
        if let Target::Window(surface) = &mut self.target {
            surface.set_vsync(&self.gpu, enabled);
        }
    }

    /// Sets the resolution the world is rendered at in a window; zero follows
    /// the swapchain. Ignored when headless.
    pub fn set_render_extent(&mut self, width: u32, height: u32) {
        self.render_extent = (width, height);
    }

    /// Configures the swapchain again before the next frame.
    pub fn request_resize(&mut self) {
        self.resize_requested = true;
    }

    /// Gives an offscreen target a new size; a window follows its drawable
    /// area given with each draw instead. Returns whether the image was replaced.
    pub fn resize_offscreen(&mut self, width: u32, height: u32) -> bool {
        match &mut self.target {
            Target::Offscreen(target) => target.resize(&self.gpu, width, height),
            Target::Window(_) => false,
        }
    }

    /// The offscreen target's image, to sample or read; none in a window.
    pub fn offscreen(&self) -> Option<&OffscreenTarget> {
        match &self.target {
            Target::Offscreen(target) => Some(target),
            Target::Window(_) => None,
        }
    }

    /// Replaces the interface font atlas with `width` by `height` RGBA8
    /// pixels. Returns false when the pixels do not fit that size.
    pub fn set_ui_atlas(&mut self, width: u32, height: u32, rgba: &[u8]) -> bool {
        self.ui.set_atlas(&self.gpu, width, height, rgba)
    }

    /// Uploads an RGBA image as an interface texture and returns its id, or
    /// zero when the image is empty or too short.
    pub fn create_ui_texture(&mut self, width: u32, height: u32, rgba: &[u8]) -> u64 {
        self.ui.create_texture(&self.gpu, width, height, rgba)
    }

    /// Registers a view of a texture someone else owns as an interface texture
    /// and returns its id; see [`UiPass::register_view`].
    pub fn register_ui_view(&mut self, view: &wgpu::TextureView, width: u32, height: u32) -> u64 {
        self.ui.register_view(&self.gpu, view, width, height)
    }

    /// Releases an interface texture; unknown ids are ignored.
    pub fn destroy_ui_texture(&mut self, id: u64) {
        self.ui.destroy_texture(id);
    }

    /// Hands over the interface a tree recorded for a target of `size`, which
    /// the next frame draws over the world.
    pub fn prepare_ui(&mut self, size: (u32, u32), data: &UiDrawData<'_>) {
        self.ui.prepare(&self.gpu, size, data);
        self.ui_ready = true;
    }

    /// Reads the next drawn frame back.
    pub fn request_capture(&mut self) {
        self.capture_requested = true;
    }

    /// Whether a capture is requested and not yet drawn.
    pub fn capture_pending(&self) -> bool {
        self.capture_requested
    }

    /// The captured frame, until it is taken.
    pub fn capture(&self) -> Option<&Capture> {
        self.capture.as_ref()
    }

    /// Takes the captured frame.
    pub fn take_capture(&mut self) -> Option<Capture> {
        self.capture.take()
    }

    /// Waits for every profiled frame still in flight and keeps its profile to
    /// be taken.
    pub fn finish_profile(&mut self) {
        let finished = self.world.finish_profile(&self.gpu);
        self.profiles.extend(finished);
    }

    /// How full the buffer of the grids' voxels was after the last world
    /// frame drawn, and the most it may hold on the device.
    pub fn voxel_memory(&self) -> VoxelMemory {
        self.world.voxel_memory()
    }

    /// The oldest profile read back and not yet taken.
    pub fn profile(&self) -> Option<&GpuProfile> {
        self.profiles.front()
    }

    /// Takes the oldest profile read back.
    pub fn take_profile(&mut self) -> Option<GpuProfile> {
        self.profiles.pop_front()
    }

    /// The size of the target, after configuring the swapchain for a window
    /// of `pixels` when it was asked for or the size changed. `None` when the
    /// window has no area to draw into.
    fn prepare_target(&mut self, pixels: (u32, u32)) -> Option<(u32, u32)> {
        match &mut self.target {
            Target::Window(surface) => {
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
            Target::Window(_) if self.render_extent.0 > 0 && self.render_extent.1 > 0 => {
                self.render_extent
            }
            _ => size,
        }
    }

    /// Draws one frame: the world, the overlays, the capture and the present.
    /// The world is uploaded and its passes recorded first, while the GPU may
    /// still be drawing the frame before, and its first passes are submitted
    /// behind that frame; the renderer then waits for the GPU to finish the
    /// frame before, adopts what it measured and submits the rest. One frame
    /// is in flight, the recording costs the frame no time of its own, and
    /// the GPU has work while the rest is being submitted.
    pub fn draw(&mut self, draw: &FrameDraw<'_>) -> DrawOutcome {
        let Some(size) = self.prepare_target(draw.pixels) else {
            return DrawOutcome::Skipped;
        };
        let surface_frame = match &mut self.target {
            Target::Window(surface) => match surface.acquire(&self.gpu) {
                Some(frame) => Some(frame),
                None => return DrawOutcome::Skipped,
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
            (None, Target::Window(_)) => return DrawOutcome::Skipped,
        };
        let (rect, backdrop) = self.placement(draw, size);
        let recorded = self.record_world(draw, &view, size, (rect, backdrop));
        match recorded {
            Some(_) => self.world.wait_for_frame(&self.gpu),
            None => self.gpu.wait_idle(),
        }
        if draw.profile.is_some() {
            self.profiles.extend(self.world.finish_profile(&self.gpu));
        }
        match (draw.frame, recorded) {
            (Some(frame), Some(recorded)) => self.world.submit_frame(&self.gpu, frame, recorded),
            (None, _) => {
                if let Backdrop::Clear(color) = backdrop {
                    clear_view(&self.gpu, &view, color);
                }
            }
            (Some(_), None) => {}
        }
        let ui = std::mem::take(&mut self.ui_ready).then_some(&self.ui);
        draw_overlays(&self.gpu, &view, ui);
        if self.capture_requested {
            self.capture_requested = false;
            let pixels = match (&surface_frame, &self.target) {
                (Some(frame), Target::Window(surface)) if surface.can_capture() => {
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
                None => Capture::default(),
            });
        }
        if let (Some(frame), Target::Window(surface)) = (surface_frame, &self.target) {
            surface.present(&self.gpu, frame);
        }
        DrawOutcome::Drawn
    }

    /// Where the world of `draw` goes in a target of `size` pixels, and what
    /// lies under it: the rectangle the draw names, or the render extent
    /// fitted to the target, over black when that scales it.
    fn placement(&self, draw: &FrameDraw<'_>, size: (u32, u32)) -> (PresentRect, Backdrop) {
        let extent = self.effective_extent(size);
        match draw.placed {
            Some(rect) => (rect, draw.backdrop),
            None if extent != size => (
                PresentRect::fitted(size, extent),
                Backdrop::Clear(wgpu::Color::BLACK),
            ),
            None => (PresentRect::fitted(size, extent), draw.backdrop),
        }
    }

    /// Uploads the world of `draw` and records its passes into `view`, which
    /// is `size` pixels, at `placed`, without submitting them. Returns
    /// nothing for a draw with no world.
    fn record_world(
        &mut self,
        draw: &FrameDraw<'_>,
        view: &wgpu::TextureView,
        size: (u32, u32),
        placed: (PresentRect, Backdrop),
    ) -> Option<RecordedFrame> {
        let frame = draw.frame?;
        let mut output = Output::new(view, size).placed(placed.0);
        output = match placed.1 {
            Backdrop::Clear(color) => output.cleared_to(color),
            Backdrop::Keep => output.over(),
        };
        if let Some(lines) = draw.debug {
            output = output.with_debug(lines);
        }
        if let Some(number) = draw.profile {
            output = output.profiled(number);
        }
        self.world.record_frame(&self.gpu, frame, output)
    }
}

impl Drop for Renderer {
    /// Waits for the GPU to finish its work before the resources go.
    fn drop(&mut self) {
        self.gpu.wait_idle();
    }
}
