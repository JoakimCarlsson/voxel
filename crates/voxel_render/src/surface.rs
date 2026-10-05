//! The swapchain a window presents through.

use crate::device::{Gpu, RenderError};

/// A window surface and its configuration.
///
/// The swapchain format is an sRGB one whenever the surface offers it, as the
/// C++ renderer chose `B8G8R8A8_SRGB`: the tone map then leaves the encoding
/// to the hardware, and the interface and Dear ImGui passes write their
/// colours into it exactly as they did there. The images can be copied from,
/// when the surface allows it, so a frame can be captured.
pub struct Surface {
    /// The wgpu surface.
    surface: wgpu::Surface<'static>,
    /// The configuration last applied to it.
    config: wgpu::SurfaceConfiguration,
    /// The present modes the surface supports with this adapter.
    present_modes: Vec<wgpu::PresentMode>,
}

/// The swapchain image a frame is drawn into, until it is presented.
pub struct SurfaceFrame {
    /// The image.
    texture: wgpu::SurfaceTexture,
    /// A view of it to draw through.
    view: wgpu::TextureView,
    /// Whether the swapchain no longer matches the surface exactly and should
    /// be configured again after this frame.
    suboptimal: bool,
}

impl SurfaceFrame {
    /// The view to draw into.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// The image itself, to read a capture back from.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture.texture
    }

    /// Whether the swapchain should be configured again after this frame.
    pub fn suboptimal(&self) -> bool {
        self.suboptimal
    }
}

impl Surface {
    /// Configures `surface` for `gpu` at the given size in physical pixels.
    pub(crate) fn configure(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .ok_or(RenderError::UnsupportedSurface)?;
        let capabilities = surface.get_capabilities(&gpu.adapter);
        if let Some(format) = preferred_format(&capabilities.formats) {
            config.format = format;
        }
        if capabilities.usages.contains(wgpu::TextureUsages::COPY_SRC) {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&gpu.device, &config);
        Ok(Self {
            surface,
            config,
            present_modes: capabilities.present_modes,
        })
    }

    /// The format of the swapchain images.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// The swapchain size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Whether a frame drawn into the swapchain can be read back.
    pub fn can_capture(&self) -> bool {
        self.config.usage.contains(wgpu::TextureUsages::COPY_SRC)
    }

    /// Reconfigures the swapchain for a new size; zero-sized requests are ignored.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    /// Selects the present mode: first in, first out with vsync; without it,
    /// immediate, else mailbox, else first in, first out, as the C++ renderer
    /// chose. The swapchain is configured again when the mode changes.
    pub fn set_vsync(&mut self, gpu: &Gpu, enabled: bool) {
        let mode = if enabled {
            wgpu::PresentMode::Fifo
        } else {
            [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
                .into_iter()
                .find(|mode| self.present_modes.contains(mode))
                .unwrap_or(wgpu::PresentMode::Fifo)
        };
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.surface.configure(&gpu.device, &self.config);
        }
    }

    /// Acquires the next swapchain image, or `None` when this frame has to be skipped.
    ///
    /// A swapchain that is outdated or lost is reconfigured for the next call.
    pub fn acquire(&mut self, gpu: &Gpu) -> Option<SurfaceFrame> {
        let (texture, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => (texture, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => (texture, true),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return None;
            }
            _ => return None,
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        Some(SurfaceFrame {
            texture,
            view,
            suboptimal,
        })
    }

    /// Presents a frame drawn into.
    pub fn present(&self, gpu: &Gpu, frame: SurfaceFrame) {
        gpu.queue.present(frame.texture);
    }
}

/// The swapchain format to use among `formats`: `Bgra8UnormSrgb` when offered,
/// else the first sRGB format, else none to keep the surface's default.
fn preferred_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    formats
        .iter()
        .copied()
        .find(|format| *format == wgpu::TextureFormat::Bgra8UnormSrgb)
        .or_else(|| formats.iter().copied().find(wgpu::TextureFormat::is_srgb))
}
