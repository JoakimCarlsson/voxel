//! The sampled RGBA textures the interface pass draws with, and
//! the bind group layouts it uses.

use crate::device::Gpu;

/// The format of every interface texture: unsigned normalised
/// RGBA with no sRGB decoding, so stored bytes reach the blend unchanged.
pub(crate) const TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Bytes in one texel.
const BYTES_PER_TEXEL: u32 = 4;

/// A sampled RGBA texture together with the bind group that samples it.
pub(crate) struct SampledTexture {
    /// The GPU texture, or none when the view belongs to someone else and the
    /// texels cannot be written.
    texture: Option<wgpu::Texture>,
    /// Binds the texture and the shared sampler for the fragment stage.
    group: wgpu::BindGroup,
    /// Width in texels.
    width: u32,
    /// Height in texels.
    height: u32,
}

impl SampledTexture {
    /// Creates an empty texture of the given size, which must be nonzero.
    pub(crate) fn new(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
    ) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("interface texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TEXTURE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("interface texture"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            texture: Some(texture),
            group,
            width,
            height,
        }
    }

    /// Wraps a view of a texture someone else owns, which must be a filterable
    /// float 2D view with `TEXTURE_BINDING` usage. Its texels cannot be written
    /// through this value.
    pub(crate) fn external(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Self {
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("external interface texture"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            texture: None,
            group,
            width,
            height,
        }
    }

    /// The bind group that samples this texture.
    pub(crate) fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }

    /// Width in texels.
    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    /// Writes a block of `width` by `height` texels at (`x`, `y`) from `rgba`,
    /// whose rows are `pitch` bytes apart and which starts at the block's first
    /// texel. Blocks that leave the texture or whose data is too short are ignored.
    pub(crate) fn write(&self, gpu: &Gpu, block: TextureBlock, pitch: u32, rgba: &[u8]) -> bool {
        let fits = block.width > 0
            && block.height > 0
            && block.x.saturating_add(block.width) <= self.width
            && block.y.saturating_add(block.height) <= self.height;
        let needed = u64::from(pitch) * u64::from(block.height - 1)
            + u64::from(block.width) * u64::from(BYTES_PER_TEXEL);
        if !fits || pitch < block.width * BYTES_PER_TEXEL || (rgba.len() as u64) < needed {
            return false;
        }
        let Some(texture) = &self.texture else {
            return false;
        };
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: block.x,
                    y: block.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch),
                rows_per_image: Some(block.height),
            },
            wgpu::Extent3d {
                width: block.width,
                height: block.height,
                depth_or_array_layers: 1,
            },
        );
        true
    }

    /// Writes the whole texture from tightly packed `rgba`.
    pub(crate) fn write_all(&self, gpu: &Gpu, rgba: &[u8]) -> bool {
        self.write(
            gpu,
            TextureBlock {
                x: 0,
                y: 0,
                width: self.width,
                height: self.height,
            },
            self.width * BYTES_PER_TEXEL,
            rgba,
        )
    }
}

/// A rectangle of texels inside a texture.
#[derive(Clone, Copy)]
pub(crate) struct TextureBlock {
    /// Left edge in texels.
    pub x: u32,
    /// Top edge in texels.
    pub y: u32,
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
}

/// The bind group layout of a texture and its sampler, used by the interface pass.
pub(crate) fn texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("interface texture"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

/// The linear, clamp-to-edge sampler the interface pass uses.
pub(crate) fn texture_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("interface sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// Bytes in the screen uniform: a scale and a translate of two floats each.
pub(crate) const SCREEN_UNIFORM_SIZE: u64 = 16;

/// The bind group layout of the screen uniform, visible to the vertex stage.
pub(crate) fn screen_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("interface screen"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// A uniform buffer and the bind group exposing it to the vertex stage.
pub(crate) struct ScreenUniform {
    /// The 16-byte buffer.
    buffer: wgpu::Buffer,
    /// Binds the buffer at group 1.
    group: wgpu::BindGroup,
}

impl ScreenUniform {
    /// Creates the buffer and its bind group against `layout`.
    pub(crate) fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Self {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("interface screen"),
            size: SCREEN_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("interface screen"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self { buffer, group }
    }

    /// Writes the mapping from pixel coordinates to clip space: `scale` and
    /// `translate`, with the y axis already flipped by the caller.
    pub(crate) fn write(&self, gpu: &Gpu, scale: [f32; 2], translate: [f32; 2]) {
        let values = [scale[0], scale[1], translate[0], translate[1]];
        gpu.queue
            .write_buffer(&self.buffer, 0, bytemuck::cast_slice(&values));
    }

    /// The bind group exposing the buffer.
    pub(crate) fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }
}

/// A growable vertex or index buffer that is rewritten every frame.
pub(crate) struct StreamBuffer {
    /// The buffer, once anything was written.
    buffer: Option<wgpu::Buffer>,
    /// Its size in bytes.
    capacity: u64,
    /// Whether it is a vertex or an index buffer.
    usage: wgpu::BufferUsages,
    /// Debug label.
    label: &'static str,
}

impl StreamBuffer {
    /// Creates an empty buffer that will be allocated with `usage` on first write.
    pub(crate) fn new(label: &'static str, usage: wgpu::BufferUsages) -> Self {
        Self {
            buffer: None,
            capacity: 0,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            label,
        }
    }

    /// Writes `bytes` from the start, doubling the buffer when it is too small.
    /// The length is padded to the 4 bytes a queue write needs.
    pub(crate) fn write(&mut self, gpu: &Gpu, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let padded = (bytes.len() as u64).next_multiple_of(4);
        if self.buffer.is_none() || self.capacity < padded {
            self.capacity = (padded * 2).next_power_of_two();
            self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: self.capacity,
                usage: self.usage,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.buffer {
            if padded == bytes.len() as u64 {
                gpu.queue.write_buffer(buffer, 0, bytes);
            } else {
                let mut padded_bytes = bytes.to_vec();
                padded_bytes.resize(padded as usize, 0);
                gpu.queue.write_buffer(buffer, 0, &padded_bytes);
            }
        }
    }

    /// The buffer, when something has been written.
    pub(crate) fn get(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }
}
