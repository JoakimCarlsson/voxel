//! The Dear ImGui pass: the editor's draw lists drawn over the swapchain image
//! after the interface pass, and the textures Dear ImGui asks the renderer to
//! keep.

use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use crate::device::Gpu;
use crate::ui_texture::{
    SampledTexture, ScreenUniform, StreamBuffer, TextureBlock, expand_alpha8, screen_layout,
    texture_layout, texture_sampler,
};

/// The WGSL source of the Dear ImGui pass.
const SHADER: &str = include_str!("shaders/imgui.wgsl");

/// One Dear ImGui vertex, laid out as `ImDrawVert`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ImguiVertex {
    /// Position in Dear ImGui display units.
    pub position: [f32; 2],
    /// Texture coordinate.
    pub uv: [f32; 2],
    /// Colour packed as RGBA with red in the lowest byte.
    pub color: u32,
}

/// The indices of one draw list, in the width Dear ImGui was compiled with.
#[derive(Clone, Copy, Debug)]
pub enum ImguiIndices<'a> {
    /// 16-bit indices, Dear ImGui's default.
    Short(&'a [u16]),
    /// 32-bit indices.
    Wide(&'a [u32]),
}

impl ImguiIndices<'_> {
    /// The indices as bytes.
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Short(indices) => bytemuck::cast_slice(indices),
            Self::Wide(indices) => bytemuck::cast_slice(indices),
        }
    }

    /// The wgpu format of the indices.
    fn format(&self) -> wgpu::IndexFormat {
        match self {
            Self::Short(_) => wgpu::IndexFormat::Uint16,
            Self::Wide(_) => wgpu::IndexFormat::Uint32,
        }
    }
}

/// One draw command of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImguiCommand {
    /// Clip rectangle as left, top, right, bottom in display units.
    pub clip: [f32; 4],
    /// Texture id, as handed out by [`ImguiPass::create_texture`].
    pub texture: u64,
    /// Added to every index of the command.
    pub vertex_offset: u32,
    /// First index within the list.
    pub index_offset: u32,
    /// Number of indices.
    pub element_count: u32,
}

/// One draw list: its vertices, indices and commands.
#[derive(Clone, Copy, Debug)]
pub struct ImguiList<'a> {
    /// Vertices of the list.
    pub vertices: &'a [ImguiVertex],
    /// Indices of the list.
    pub indices: ImguiIndices<'a>,
    /// Commands of the list in order.
    pub commands: &'a [ImguiCommand],
}

/// Everything Dear ImGui produced for one frame.
#[derive(Clone, Copy, Debug)]
pub struct ImguiDrawData<'a> {
    /// Top-left of the displayed area, `ImDrawData::DisplayPos`.
    pub display_pos: [f32; 2],
    /// Size of the displayed area, `ImDrawData::DisplaySize`.
    pub display_size: [f32; 2],
    /// Pixels per display unit, `ImDrawData::FramebufferScale`.
    pub framebuffer_scale: [f32; 2],
    /// The draw lists in order.
    pub lists: &'a [ImguiList<'a>],
}

/// How a Dear ImGui texture stores its texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImguiTextureFormat {
    /// Four bytes per texel.
    Rgba32,
    /// One byte of coverage per texel, drawn as white with that alpha.
    Alpha8,
}

impl ImguiTextureFormat {
    /// Bytes in one texel.
    fn bytes_per_texel(self) -> usize {
        match self {
            Self::Rgba32 => 4,
            Self::Alpha8 => 1,
        }
    }
}

/// One draw prepared for recording.
struct PreparedDraw {
    /// Texture id.
    texture: u64,
    /// Scissor as x, y, width, height in pixels.
    scissor: [u32; 4],
    /// Index range within the list.
    indices: Range<u32>,
    /// Added to each index.
    base_vertex: i32,
}

/// One list prepared for recording: its byte ranges and its draws.
struct PreparedList {
    /// Byte range in the vertex buffer.
    vertices: Range<u64>,
    /// Byte range in the index buffer.
    indices: Range<u64>,
    /// Format of the indices.
    format: wgpu::IndexFormat,
    /// The draws of the list.
    draws: Vec<PreparedDraw>,
}

/// The Dear ImGui pipeline with its textures and per-frame buffers.
pub struct ImguiPass {
    /// Alpha blended triangle pipeline.
    pipeline: wgpu::RenderPipeline,
    /// Layout of a texture and its sampler.
    texture_layout: wgpu::BindGroupLayout,
    /// Shared sampler.
    sampler: wgpu::Sampler,
    /// Display unit to clip space mapping.
    screen: ScreenUniform,
    /// Vertex bytes of the frame.
    vertices: StreamBuffer,
    /// Index bytes of the frame.
    indices: StreamBuffer,
    /// Textures by id.
    textures: HashMap<u64, SampledTexture>,
    /// The next id to hand out.
    next_texture: u64,
    /// The lists of the last [`ImguiPass::prepare`].
    lists: Vec<PreparedList>,
}

impl ImguiPass {
    /// Builds the pipeline for colour attachments of `target_format`.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let texture_layout = texture_layout(device);
        let screen_layout = screen_layout(device);
        let sampler = texture_sampler(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imgui"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("imgui"),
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
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 16,
                shader_location: 2,
            },
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("imgui"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ImguiVertex>() as u64,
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
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let screen = ScreenUniform::new(gpu, &screen_layout);
        Self {
            pipeline,
            texture_layout,
            sampler,
            screen,
            vertices: StreamBuffer::new("imgui vertices", wgpu::BufferUsages::VERTEX),
            indices: StreamBuffer::new("imgui indices", wgpu::BufferUsages::INDEX),
            textures: HashMap::new(),
            next_texture: 1,
            lists: Vec::new(),
        }
    }

    /// Creates a texture from the whole of `pixels` and returns its id, or zero
    /// when a side is zero or `pixels` is shorter than the size requires.
    pub fn create_texture(
        &mut self,
        gpu: &Gpu,
        width: u32,
        height: u32,
        format: ImguiTextureFormat,
        pixels: &[u8],
    ) -> u64 {
        let texels = width as usize * height as usize;
        if texels == 0 || pixels.len() < texels * format.bytes_per_texel() {
            return 0;
        }
        let texture = SampledTexture::new(gpu, &self.texture_layout, &self.sampler, width, height);
        let whole = &pixels[..texels * format.bytes_per_texel()];
        match format {
            ImguiTextureFormat::Rgba32 => texture.write_all(gpu, whole),
            ImguiTextureFormat::Alpha8 => texture.write_all(gpu, &expand_alpha8(whole)),
        };
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, texture);
        id
    }

    /// Writes `block` of texture `id` from `pixels`, the whole texture's pixels
    /// in `format`. Returns false for an unknown id or a block or buffer that
    /// does not fit.
    pub fn update_texture(
        &self,
        gpu: &Gpu,
        id: u64,
        format: ImguiTextureFormat,
        block: TextureBlock,
        pixels: &[u8],
    ) -> bool {
        let Some(texture) = self.textures.get(&id) else {
            return false;
        };
        let bytes = format.bytes_per_texel();
        let pitch = texture.width() as usize * bytes;
        let start = block.y as usize * pitch + block.x as usize * bytes;
        let rows = block.height as usize;
        let row_bytes = block.width as usize * bytes;
        if rows == 0 || row_bytes == 0 || pixels.len() < start + (rows - 1) * pitch + row_bytes {
            return false;
        }
        match format {
            ImguiTextureFormat::Rgba32 => texture.write(gpu, block, pitch as u32, &pixels[start..]),
            ImguiTextureFormat::Alpha8 => {
                let mut coverage = Vec::with_capacity(row_bytes * rows);
                for row in 0..rows {
                    let from = start + row * pitch;
                    coverage.extend_from_slice(&pixels[from..from + row_bytes]);
                }
                texture.write(gpu, block, block.width * 4, &expand_alpha8(&coverage))
            }
        }
    }

    /// Releases a texture; unknown ids are ignored.
    pub fn destroy_texture(&mut self, id: u64) {
        self.textures.remove(&id);
    }

    /// Uploads the frame's geometry and resolves every command's scissor
    /// against the framebuffer the data describes, at most `size` pixels.
    pub fn prepare(&mut self, gpu: &Gpu, size: (u32, u32), data: &ImguiDrawData<'_>) {
        self.lists.clear();
        let scale = data.framebuffer_scale;
        let fb_width = (data.display_size[0] * scale[0]).min(size.0 as f32);
        let fb_height = (data.display_size[1] * scale[1]).min(size.1 as f32);
        if fb_width.is_nan() || fb_height.is_nan() || fb_width <= 0.0 || fb_height <= 0.0 {
            return;
        }
        let mut vertex_bytes: Vec<u8> = Vec::new();
        let mut index_bytes: Vec<u8> = Vec::new();
        for list in data.lists {
            if list.commands.is_empty() || list.vertices.is_empty() {
                continue;
            }
            let vertex_start = vertex_bytes.len() as u64;
            vertex_bytes.extend_from_slice(bytemuck::cast_slice(list.vertices));
            let index_start = index_bytes.len() as u64;
            index_bytes.extend_from_slice(list.indices.bytes());
            let index_end = index_bytes.len() as u64;
            index_bytes.resize(index_bytes.len().next_multiple_of(4), 0);
            let index_count = (index_end - index_start) / index_size(&list.indices);
            let mut draws = Vec::new();
            for command in list.commands {
                let end = u64::from(command.index_offset) + u64::from(command.element_count);
                if command.element_count == 0
                    || end > index_count
                    || !self.textures.contains_key(&command.texture)
                {
                    continue;
                }
                let left = ((command.clip[0] - data.display_pos[0]) * scale[0]).max(0.0);
                let top = ((command.clip[1] - data.display_pos[1]) * scale[1]).max(0.0);
                let right = ((command.clip[2] - data.display_pos[0]) * scale[0]).min(fb_width);
                let bottom = ((command.clip[3] - data.display_pos[1]) * scale[1]).min(fb_height);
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
                draws.push(PreparedDraw {
                    texture: command.texture,
                    scissor,
                    indices: command.index_offset..command.index_offset + command.element_count,
                    base_vertex: command.vertex_offset as i32,
                });
            }
            self.lists.push(PreparedList {
                vertices: vertex_start..vertex_bytes.len() as u64,
                indices: index_start..index_end,
                format: list.indices.format(),
                draws,
            });
        }
        if self.lists.is_empty() {
            return;
        }
        self.vertices.write(gpu, &vertex_bytes);
        self.indices.write(gpu, &index_bytes);
        let width = data.display_size[0];
        let height = data.display_size[1];
        let scale_x = 2.0 / width;
        let scale_y = 2.0 / height;
        self.screen.write(
            gpu,
            [scale_x, -scale_y],
            [
                -1.0 - data.display_pos[0] * scale_x,
                1.0 + data.display_pos[1] * scale_y,
            ],
        );
    }

    /// Records the draws of the last [`ImguiPass::prepare`] into `pass`.
    pub fn render(&self, pass: &mut wgpu::RenderPass<'_>) {
        let (Some(vertices), Some(indices)) = (self.vertices.get(), self.indices.get()) else {
            return;
        };
        if self.lists.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, self.screen.group(), &[]);
        for list in &self.lists {
            pass.set_vertex_buffer(0, vertices.slice(list.vertices.clone()));
            pass.set_index_buffer(indices.slice(list.indices.clone()), list.format);
            for draw in &list.draws {
                let Some(texture) = self.textures.get(&draw.texture) else {
                    continue;
                };
                pass.set_bind_group(0, texture.group(), &[]);
                pass.set_scissor_rect(
                    draw.scissor[0],
                    draw.scissor[1],
                    draw.scissor[2],
                    draw.scissor[3],
                );
                pass.draw_indexed(draw.indices.clone(), draw.base_vertex, 0..1);
            }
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
        data: &ImguiDrawData<'_>,
    ) {
        self.prepare(gpu, size, data);
        if self.lists.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("imgui"),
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

/// Bytes in one index of `indices`.
fn index_size(indices: &ImguiIndices<'_>) -> u64 {
    match indices {
        ImguiIndices::Short(_) => 2,
        ImguiIndices::Wide(_) => 4,
    }
}
