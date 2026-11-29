//! The renderer of a run, windowed or offscreen, and what is done with the
//! frames it draws: the render frame built from the scene, the capture and the
//! screenshot.

use std::path::Path;
use std::sync::Arc;

use voxel_core::Zone;
use voxel_diagnostic::{active, names};
use voxel_render::frame::Extent;
use voxel_render::{Backdrop, Capture, FrameDraw, Renderer, wgpu};
use voxel_window::Window;

use crate::Scene;
use crate::error::{EngineError, EngineResult};
use crate::host_profile::{
    collect_gpu_profiles, record_gpu_memory, record_render_counters, record_voxel_memory,
};

/// What the render frame of the frame in flight is built from. The frame
/// itself borrows the scene, so it is built where it is drawn, and nothing
/// touches the scene between the two.
#[derive(Clone, Copy, Debug)]
pub struct FrameRequest {
    /// The size the world renders at.
    pub extent: Extent,
    /// Seconds since the previous frame.
    pub delta_seconds: f32,
}

/// The renderer and the capture it hands back.
pub struct RenderHost {
    /// The device, target and passes.
    renderer: Renderer,
    /// The frame read back by the last capture, until it is saved.
    captured: Option<Capture>,
}

impl RenderHost {
    /// Creates a renderer presenting to a window, or drawing offscreen at
    /// `size` pixels when there is none.
    ///
    /// # Errors
    ///
    /// The reason no renderer could be created.
    pub fn create(
        window: Option<&Arc<Window>>,
        size: (u32, u32),
        vsync: bool,
    ) -> EngineResult<Self> {
        let renderer = match window {
            Some(window) => {
                let (width, height) = window.pixel_size();
                let mut renderer =
                    Renderer::for_window(window.clone(), width.max(1), height.max(1))
                        .map_err(failed_to_create)?;
                renderer.set_vsync(vsync);
                renderer
            }
            None => Renderer::headless(size.0, size.1).map_err(failed_to_create)?,
        };
        Ok(Self {
            renderer,
            captured: None,
        })
    }

    /// The renderer.
    pub const fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// Asks the renderer to resize its target before the next draw.
    pub fn request_resize(&mut self) {
        self.renderer.request_resize();
    }

    /// Whether a capture is requested and not yet drawn.
    pub fn capture_pending(&self) -> bool {
        self.renderer.capture_pending()
    }

    /// Asks for the next drawn frame to be read back.
    pub fn request_capture(&mut self) {
        self.renderer.request_capture();
    }

    /// Takes the finished capture from the renderer, keeping it for
    /// [`RenderHost::save_screenshot`]. Returns whether there was one.
    pub fn take_capture(&mut self) -> bool {
        self.captured = self.renderer.take_capture();
        self.captured.is_some()
    }

    /// Writes the capture taken as a PNG at `path`, creating its folders, and
    /// reports it on the standard output.
    ///
    /// # Errors
    ///
    /// When there is no capture, it holds no pixels or the file cannot be
    /// written.
    pub fn save_screenshot(&mut self, path: &Path) -> EngineResult {
        let capture = self
            .captured
            .take()
            .filter(|capture| !capture.pixels.is_empty())
            .ok_or_else(|| EngineError::new("The screenshot could not be read back"))?;
        let png = voxel_image::encode_png(capture.width, capture.height, &capture.pixels)
            .map_err(|problem| EngineError::new(format!("{}: {problem:?}", path.display())))?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|problem| EngineError::new(format!("{}: {problem}", parent.display())))?;
        }
        std::fs::write(path, png)
            .map_err(|problem| EngineError::new(format!("{}: {problem}", path.display())))?;
        println!(
            "wrote {} ({}x{})",
            path.display(),
            capture.width,
            capture.height
        );
        Ok(())
    }

    /// Builds the render frame of the scene and draws it at `pixels` with the
    /// world rendered at the request's extent, recording the frame's counters
    /// and handing the GPU's results to the profiler. The scene is then told
    /// how full the renderer's voxel buffer is.
    ///
    /// # Errors
    ///
    /// When the render extent is empty.
    pub fn draw(
        &mut self,
        scene: &mut Scene,
        request: &FrameRequest,
        pixels: (u32, u32),
    ) -> EngineResult {
        if request.extent.width == 0 || request.extent.height == 0 {
            return Err(EngineError::new("The render resolution is empty"));
        }
        let mut frame = {
            let _zone = Zone::open(names::intern("build render frame"));
            scene.render_frame(request.extent)
        };
        frame.delta_seconds = request.delta_seconds;
        record_render_counters(&frame);
        let background = frame.environment.background;
        let clear = wgpu::Color {
            r: f64::from(background.r),
            g: f64::from(background.g),
            b: f64::from(background.b),
            a: 1.0,
        };
        let mut draw = FrameDraw::world(&frame, pixels).on(Backdrop::Clear(clear));
        if active::profiling() {
            record_gpu_memory(&self.renderer);
            draw = draw.profiled(active::frame_index());
            active::expect_gpu();
        }
        self.renderer
            .set_render_extent(request.extent.width, request.extent.height);
        {
            let _zone = Zone::open(names::intern("draw"));
            self.renderer.draw(&draw);
        }
        collect_gpu_profiles(&mut self.renderer);
        let memory = self.renderer.voxel_memory();
        record_voxel_memory(&memory);
        scene.set_voxel_memory(memory);
        Ok(())
    }
}

/// The failure of a renderer that could not be created.
fn failed_to_create(problem: voxel_render::RenderError) -> EngineError {
    EngineError::new(format!("Could not create the renderer: {problem}"))
}
