//! Headless rendering with CPU readback, and the screenshot readback of any
//! eight bit colour texture.

use crate::destination::Output;
use crate::device::{Gpu, RenderError};
use crate::frame::RenderFrame;
use crate::world::WorldRenderer;

/// Bytes per pixel of the offscreen RGBA8 target.
const BYTES_PER_PIXEL: u32 = 4;

/// The format offscreen targets are rendered in.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// A texture to render into without a window, and read back or sample
/// afterwards, for instance through [`UiPass::register_view`](crate::UiPass::register_view).
pub struct OffscreenTarget {
    /// The texture rendered into.
    texture: wgpu::Texture,
    /// A view of it to draw through.
    view: wgpu::TextureView,
    /// Width in pixels.
    width: u32,
    /// Height in pixels.
    height: u32,
}

impl OffscreenTarget {
    /// Creates a `width` by `height` target in [`OFFSCREEN_FORMAT`], at least one pixel each way.
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            width,
            height,
        }
    }

    /// The view to draw into.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// The output that fills the whole target, to pass to
    /// [`WorldRenderer::render_to`](crate::WorldRenderer::render_to).
    pub fn output(&self) -> Output<'_> {
        Output::new(&self.view, self.size())
    }

    /// Gives the target a new size, replacing its image, when it differs from
    /// the current one. Returns whether it was replaced. The image starts
    /// empty, so render into it before reading it back.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) -> bool {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) == self.size() {
            return false;
        }
        *self = Self::new(gpu, width, height);
        true
    }

    /// The target size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Copies the target into a mapped buffer and returns it as tightly packed RGBA8.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::Readback`] when the GPU buffer cannot be mapped.
    pub fn read_rgba8(&self, gpu: &Gpu) -> Result<Vec<u8>, RenderError> {
        read_texture_rgba8(gpu, &self.texture)
    }
}

/// Reads an eight bit colour texture back as tightly packed RGBA8, the way the
/// C++ renderer captures its swapchain image: the stored bytes as they are,
/// sRGB encoded when the format is, red and blue swapped back for a BGRA
/// format, and alpha forced opaque. The texture needs `COPY_SRC` usage.
///
/// # Errors
///
/// Returns [`RenderError::Readback`] when the GPU buffer cannot be mapped, and
/// [`RenderError::UnsupportedReadback`] for a format that is not eight bit RGBA
/// or BGRA.
pub fn read_texture_rgba8(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Vec<u8>, RenderError> {
    let swap_red_and_blue = match texture.format() {
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
        format => return Err(RenderError::UnsupportedReadback(format)),
    };
    let size = texture.size();
    let (width, height) = (size.width, size.height);
    let row_bytes = width * BYTES_PER_PIXEL;
    let padded_row_bytes = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("texture readback"),
        size: u64::from(padded_row_bytes) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row_bytes),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    receiver
        .recv()
        .map_err(|_| RenderError::ReadbackLost)?
        .map_err(RenderError::Readback)?;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|_| RenderError::ReadbackLost)?;
    let mut pixels = Vec::with_capacity(row_bytes as usize * height as usize);
    for row in mapped.chunks_exact(padded_row_bytes as usize) {
        for pixel in row[..row_bytes as usize].as_chunks::<4>().0 {
            let (red, blue) = if swap_red_and_blue {
                (pixel[2], pixel[0])
            } else {
                (pixel[0], pixel[2])
            };
            pixels.extend_from_slice(&[red, pixel[1], blue, 255]);
        }
    }
    Ok(pixels)
}

/// Renders a `width` by `height` image cleared to `color` and returns it as tightly packed RGBA8.
///
/// # Errors
///
/// Returns [`RenderError::Readback`] when the GPU buffer cannot be mapped.
pub fn render_clear_rgba8(
    gpu: &Gpu,
    width: u32,
    height: u32,
    color: wgpu::Color,
) -> Result<Vec<u8>, RenderError> {
    let target = OffscreenTarget::new(gpu, width, height);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target.view(),
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    gpu.queue.submit([encoder.finish()]);
    target.read_rgba8(gpu)
}

/// Renders a scene frame headless and returns it as tightly packed RGBA8.
///
/// The frame is rendered `1 + settle_frames` times into one renderer, so
/// temporal accumulation (denoising, anti-aliasing, fog, clouds, exposure)
/// has settled when the last image is read back.
///
/// # Errors
///
/// Returns [`RenderError::Readback`] when the GPU buffer cannot be mapped.
pub fn render_scene_rgba8(
    gpu: &Gpu,
    frame: &RenderFrame<'_>,
    settle_frames: u32,
) -> Result<Vec<u8>, RenderError> {
    let target = OffscreenTarget::new(gpu, frame.extent.width.max(1), frame.extent.height.max(1));
    let mut renderer = WorldRenderer::new(gpu, OFFSCREEN_FORMAT);
    for _ in 0..=settle_frames {
        renderer.render_to(gpu, frame, target.output());
    }
    target.read_rgba8(gpu)
}
