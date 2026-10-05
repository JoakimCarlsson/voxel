//! The game interface pass: the draw data of the `voxel::ui` control tree
//! drawn over the swapchain image after the tone map.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use crate::device::Gpu;
use crate::ui_texture::{
    SampledTexture, ScreenUniform, StreamBuffer, TEXTURE_FORMAT, screen_layout, texture_layout,
    texture_sampler,
};

/// The WGSL source of the interface pass.
const SHADER: &str = include_str!("shaders/ui.wgsl");

/// How the fragment shader reads a vertex: a textured quad, a rounded SDF fill,
/// a rounded SDF outline or glyph coverage.
pub mod mode {
    /// Texture sample multiplied by the tint.
    pub const TEXTURED: u32 = 0;
    /// Rounded rectangle fill.
    pub const ROUNDED_FILL: u32 = 1;
    /// Rounded rectangle outline.
    pub const ROUNDED_STROKE: u32 = 2;
    /// Atlas alpha as coverage.
    pub const GLYPH: u32 = 3;
}

/// One interface vertex, laid out exactly as the C++ `ui::DrawVertex`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct UiVertex {
    /// Position in pixels from the top-left corner.
    pub position: [f32; 2],
    /// Texture coordinate.
    pub uv: [f32; 2],
    /// Centre of the rectangle the vertex belongs to, in pixels.
    pub rect_center: [f32; 2],
    /// Half the rectangle's size, in pixels.
    pub rect_half: [f32; 2],
    /// Tint packed as RGBA with red in the lowest byte.
    pub color: u32,
    /// Corner radii in pixels: top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
    /// Outline width in pixels: the whole of a stroke, or the border inside a
    /// rounded fill when above zero.
    pub stroke: f32,
    /// Border colour of a rounded fill, packed like `color`.
    pub border_color: u32,
    /// One of the [`mode`] values.
    pub mode: u32,
}

/// A run of indices drawn with one texture under one clip rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiCommand {
    /// First index of the run.
    pub first_index: u32,
    /// Number of indices in the run.
    pub index_count: u32,
    /// Clip rectangle as left, top, right, bottom in pixels.
    pub clip: [f32; 4],
    /// Texture to sample, or zero for the font atlas.
    pub texture: u64,
}

/// The vertices, indices and commands of one frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct UiDrawData<'a> {
    /// Vertices every index refers to.
    pub vertices: &'a [UiVertex],
    /// Triangle list indices.
    pub indices: &'a [u32],
    /// Draw runs in order.
    pub commands: &'a [UiCommand],
}

/// One draw prepared for recording: a scissor and a run of indices.
struct PreparedDraw {
    /// Texture id, or zero for the atlas.
    texture: u64,
    /// Scissor as x, y, width, height in pixels.
    scissor: [u32; 4],
    /// First index.
    first_index: u32,
    /// Index count.
    index_count: u32,
}

/// The interface pipeline with its atlas, textures and per-frame buffers.
pub struct UiPass {
    /// Alpha blended triangle pipeline.
    pipeline: wgpu::RenderPipeline,
    /// Layout of a texture and its sampler.
    texture_layout: wgpu::BindGroupLayout,
    /// Shared sampler.
    sampler: wgpu::Sampler,
    /// Pixel to clip space mapping.
    screen: ScreenUniform,
    /// Vertex bytes of the frame.
    vertices: StreamBuffer,
    /// Index bytes of the frame.
    indices: StreamBuffer,
    /// The font atlas, a white texel until the first upload.
    atlas: SampledTexture,
    /// Textures created for the control tree, by id.
    textures: HashMap<u64, SampledTexture>,
    /// The next id to hand out.
    next_texture: u64,
    /// The draws of the last [`UiPass::prepare`].
    draws: Vec<PreparedDraw>,
}

impl UiPass {
    /// Builds the pipeline for colour attachments of `target_format`.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let texture_layout = texture_layout(device);
        let screen_layout = screen_layout(device);
        let sampler = texture_sampler(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui"),
            bind_group_layouts: &[Some(&texture_layout), Some(&screen_layout)],
            immediate_size: 0,
        });
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 8,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 16,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 24,
                shader_location: 3,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 32,
                shader_location: 4,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 36,
                shader_location: 5,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 52,
                shader_location: 6,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 56,
                shader_location: 7,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 60,
                shader_location: 8,
            },
        ];
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState {
                        color: premultiplied,
                        alpha: premultiplied,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let screen = ScreenUniform::new(gpu, &screen_layout);
        let atlas = SampledTexture::new(gpu, &texture_layout, &sampler, 1, 1);
        atlas.write_all(gpu, &[u8::MAX; 4]);
        Self {
            pipeline,
            texture_layout,
            sampler,
            screen,
            vertices: StreamBuffer::new("ui vertices", wgpu::BufferUsages::VERTEX),
            indices: StreamBuffer::new("ui indices", wgpu::BufferUsages::INDEX),
            atlas,
            textures: HashMap::new(),
            next_texture: 1,
            draws: Vec::new(),
        }
    }

    /// The format interface textures and the atlas are created with.
    pub fn texture_format() -> wgpu::TextureFormat {
        TEXTURE_FORMAT
    }

    /// Replaces the font atlas pixels. The texture is recreated when the size
    /// differs from the current one. Returns false when `rgba` is not
    /// `width * height * 4` bytes or a side is zero.
    pub fn set_atlas(&mut self, gpu: &Gpu, width: u32, height: u32, rgba: &[u8]) -> bool {
        if width == 0
            || height == 0
            || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4
        {
            return false;
        }
        if self.atlas.width() != width || self.atlas.height() != height {
            self.atlas =
                SampledTexture::new(gpu, &self.texture_layout, &self.sampler, width, height);
        }
        self.atlas.write_all(gpu, rgba)
    }

    /// Uploads an RGBA image as a texture and returns its id, or zero when the
    /// image is empty or has too few pixels.
    pub fn create_texture(&mut self, gpu: &Gpu, width: u32, height: u32, rgba: &[u8]) -> u64 {
        if width == 0
            || height == 0
            || (rgba.len() as u64) < u64::from(width) * u64::from(height) * 4
        {
            return 0;
        }
        let texture = SampledTexture::new(gpu, &self.texture_layout, &self.sampler, width, height);
        let length = width as usize * height as usize * 4;
        texture.write_all(gpu, &rgba[..length]);
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, texture);
        id
    }

    /// Registers a view of a texture someone else owns as a texture the
    /// interface can draw, and returns its id, or zero when a side is zero. The
    /// view must be a filterable float 2D view of a texture with
    /// `TEXTURE_BINDING` usage, and the owner keeps the texture alive for as
    /// long as the id is drawn; the pass only samples it. The bytes are read as
    /// they are stored, so an sRGB texture reaches the blend decoded to linear.
    pub fn register_view(
        &mut self,
        gpu: &Gpu,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> u64 {
        if width == 0 || height == 0 {
            return 0;
        }
        let texture = SampledTexture::external(
            gpu,
            &self.texture_layout,
            &self.sampler,
            view,
            width,
            height,
        );
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, texture);
        id
    }

    /// Releases a texture; unknown ids are ignored.
    pub fn destroy_texture(&mut self, id: u64) {
        self.textures.remove(&id);
    }

    /// Uploads the frame's geometry and resolves each command's scissor against
    /// a target of `size` pixels. Empty data prepares nothing.
    pub fn prepare(&mut self, gpu: &Gpu, size: (u32, u32), data: &UiDrawData<'_>) {
        self.draws.clear();
        if data.indices.is_empty() || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.vertices
            .write(gpu, bytemuck::cast_slice(data.vertices));
        self.indices.write(gpu, bytemuck::cast_slice(data.indices));
        let width = size.0 as f32;
        let height = size.1 as f32;
        self.screen
            .write(gpu, [2.0 / width, -2.0 / height], [-1.0, 1.0]);
        for command in data.commands {
            let end = u64::from(command.first_index) + u64::from(command.index_count);
            if command.index_count == 0 || end > data.indices.len() as u64 {
                continue;
            }
            let left = command.clip[0].max(0.0);
            let top = command.clip[1].max(0.0);
            let right = command.clip[2].min(width);
            let bottom = command.clip[3].min(height);
            if right.is_nan() || bottom.is_nan() || right <= left || bottom <= top {
                continue;
            }
            let scissor = [
                left as u32,
                top as u32,
                (right - left) as u32,
                (bottom - top) as u32,
            ];
            if scissor[2] == 0 || scissor[3] == 0 {
                continue;
            }
            self.draws.push(PreparedDraw {
                texture: command.texture,
                scissor,
                first_index: command.first_index,
                index_count: command.index_count,
            });
        }
    }

    /// Records the draws of the last [`UiPass::prepare`] into `pass`, whose
    /// attachment must be the size given to it and of the format this pass was
    /// built for.
    pub fn render(&self, pass: &mut wgpu::RenderPass<'_>) {
        let (Some(vertices), Some(indices)) = (self.vertices.get(), self.indices.get()) else {
            return;
        };
        if self.draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, self.screen.group(), &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for draw in &self.draws {
            let texture = self.textures.get(&draw.texture).unwrap_or(&self.atlas);
            pass.set_bind_group(0, texture.group(), &[]);
            pass.set_scissor_rect(
                draw.scissor[0],
                draw.scissor[1],
                draw.scissor[2],
                draw.scissor[3],
            );
            pass.draw_indexed(
                draw.first_index..draw.first_index + draw.index_count,
                0,
                0..1,
            );
        }
    }

    /// Prepares `data` and draws it over `view`, which is `size` pixels, keeping
    /// what the view already holds.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        data: &UiDrawData<'_>,
    ) {
        self.prepare(gpu, size, data);
        if self.draws.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.render(&mut pass);
    }
}
