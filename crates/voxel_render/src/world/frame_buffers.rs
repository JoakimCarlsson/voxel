//! The buffers every world pass binds as group 0, and what keeps them current
//! from one frame to the next.

use std::collections::HashMap;

use crate::cell_index;
use crate::device::Gpu;
use crate::frame::{GridHandle, RenderFrame, WorldVolume as Placement};
use crate::gpu_light::GpuLight;
use crate::grid_table::{GridRecord, OccupancyCache, PaletteEntry, records};
use crate::uniforms::{FrameHistory, FrameUniforms, GridCounts, WorldState};
use crate::world::culling::{self, Visible};
use crate::world::grow_buffer::GrowBuffer;
use crate::world::layout;
use crate::world::particles::ParticleVolume;
use crate::world::volume::{self, Cells, GridKey};

/// Side in pixels of a tile of the light clusters.
pub const CLUSTER_TILE: u32 = 8;

/// Lights one word of a cluster holds.
const LIGHTS_PER_WORD: u32 = 32;

/// Side of the cloud shadow map and the cover map in texels.
const MAP_SIZE: u32 = 256;

/// A single channel float map of `size` texels a side, and a view of it.
fn map_texture(
    device: &wgpu::Device,
    label: &str,
    size: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// The identity of a grid's contents, to tell when they must be packed again.
type ContentKey = (GridHandle, u64);

/// The frame block, lights, grids and cell indexes, and the bind group over them.
pub struct FrameBuffers {
    /// The frame block.
    uniforms: wgpu::Buffer,
    /// The lights.
    lights: GrowBuffer,
    /// The grid records, then the same grids' records of the previous frame.
    grids: GrowBuffer,
    /// The voxels and occupancy of every grid.
    voxels: GrowBuffer,
    /// The palettes of every grid.
    palettes: GrowBuffer,
    /// The shadow and glass cell indexes, then the smoke densities.
    aux: GrowBuffer,
    /// The grids the primary pass draws, by grid table index.
    visible: GrowBuffer,
    /// The lights that reach each tile of the screen, one bit per light.
    clusters: GrowBuffer,
    /// The grid id of every cell of the world, and its occupancy levels.
    world: Cells,
    /// The shadow of the clouds on the ground.
    cloud_shadow: (wgpu::Texture, wgpu::TextureView),
    /// The height of the highest cover above each ground texel.
    cover: (wgpu::Texture, wgpu::TextureView),
    /// A one texel map to bind where a pass writes the real one.
    blank: (wgpu::Texture, wgpu::TextureView),
    /// The layout of the group.
    layout: wgpu::BindGroupLayout,
    /// The group, rebuilt when a buffer is replaced.
    group: wgpu::BindGroup,
    /// The group for the passes that write the maps.
    blank_group: wgpu::BindGroup,
    /// Occupancy of grids between frames.
    occupancy: OccupancyCache,
    /// The contents the voxel and palette buffers hold.
    contents: Vec<ContentKey>,
    /// The grids with a voxel that transmits light, as of the last packing.
    transmissive: Vec<u32>,
    /// The records of the frame before, by grid.
    previous: HashMap<GridHandle, GridRecord>,
    /// The records and volume the cell indexes were built from.
    indexed: (Vec<GridRecord>, Option<Placement>),
    /// The shadow and glass cell indexes as built.
    index_words: Vec<u32>,
    /// Grids in the glass index and the offset of the glass index.
    glass: (u32, u32),
    /// How many grids the indexes hold and where.
    counts: GridCounts,
    /// The grids the last upload drew.
    drawn: Visible,
}

impl FrameBuffers {
    /// Creates empty buffers.
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniforms"),
            size: size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = layout::frame_layout(device);
        let mut buffers = Self {
            lights: GrowBuffer::new(device, "lights"),
            grids: GrowBuffer::new(device, "grids"),
            voxels: GrowBuffer::new(device, "voxels"),
            palettes: GrowBuffer::new(device, "palettes"),
            aux: GrowBuffer::new(device, "auxiliary words"),
            visible: GrowBuffer::new(device, "visible grids"),
            clusters: GrowBuffer::new(device, "light clusters"),
            world: Cells::new(gpu, &layout),
            cloud_shadow: map_texture(device, "cloud shadow", MAP_SIZE),
            cover: map_texture(device, "cover map", MAP_SIZE),
            blank: map_texture(device, "blank map", 1),
            layout,
            group: Self::placeholder(device),
            blank_group: Self::placeholder(device),
            uniforms,
            occupancy: OccupancyCache::default(),
            contents: Vec::new(),
            transmissive: Vec::new(),
            previous: HashMap::new(),
            indexed: (Vec::new(), None),
            index_words: Vec::new(),
            glass: (0, 0),
            counts: GridCounts::default(),
            drawn: Visible::default(),
        };
        buffers.rebind(device);
        buffers
    }

    /// A group that is replaced before it is used.
    fn placeholder(device: &wgpu::Device) -> wgpu::BindGroup {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("placeholder"),
            entries: &[],
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("placeholder"),
            layout: &layout,
            entries: &[],
        })
    }

    /// Creates the group over the buffers, with `maps` as the cloud shadow and cover maps.
    fn bind(&self, device: &wgpu::Device, maps: [&wgpu::TextureView; 2]) -> wgpu::BindGroup {
        let storage = [
            (1, self.lights.buffer()),
            (2, self.grids.buffer()),
            (3, self.voxels.buffer()),
            (4, self.palettes.buffer()),
            (5, self.aux.buffer()),
            (8, self.world.buffer()),
            (9, self.clusters.buffer()),
            (10, self.visible.buffer()),
        ];
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.uniforms.as_entire_binding(),
        }];
        entries.extend(
            storage
                .iter()
                .map(|&(binding, buffer)| wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }),
        );
        entries.extend(
            maps.iter()
                .enumerate()
                .map(|(index, view)| wgpu::BindGroupEntry {
                    binding: index as u32 + 6,
                    resource: wgpu::BindingResource::TextureView(view),
                }),
        );
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &self.layout,
            entries: &entries,
        })
    }

    /// Rebuilds the groups after a buffer was replaced.
    fn rebind(&mut self, device: &wgpu::Device) {
        self.group = self.bind(device, [&self.cloud_shadow.1, &self.cover.1]);
        self.blank_group = self.bind(device, [&self.blank.1, &self.blank.1]);
    }

    /// The layout of group 0.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The group to bind as group 0.
    pub fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }

    /// The group for the passes that write the cloud shadow or cover map.
    pub fn blank_group(&self) -> &wgpu::BindGroup {
        &self.blank_group
    }

    /// The view the cloud shadow pass writes.
    pub fn cloud_shadow_view(&self) -> &wgpu::TextureView {
        &self.cloud_shadow.1
    }

    /// The view the cover pass writes.
    pub fn cover_view(&self) -> &wgpu::TextureView {
        &self.cover.1
    }

    /// The grids the last upload drew, far ones first.
    pub fn drawn(&self) -> &Visible {
        &self.drawn
    }

    /// The world volume.
    pub fn world(&self) -> &Cells {
        &self.world
    }

    /// The light cluster tiles across and down a target of `extent`.
    pub fn cluster_tiles(extent: (u32, u32)) -> (u32, u32) {
        (
            extent.0.div_ceil(CLUSTER_TILE),
            extent.1.div_ceil(CLUSTER_TILE),
        )
    }

    /// Uploads a frame: lights, grids with their voxels and palettes when
    /// those changed, the world volume's work, the cell indexes, the smoke
    /// densities, the grids to draw and the frame block.
    pub fn upload(
        &mut self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        history: &FrameHistory,
        volume: &ParticleVolume,
        options: UploadOptions,
    ) {
        let mut replaced = false;
        let lights: Vec<GpuLight> = frame.lights.iter().map(GpuLight::from).collect();
        replaced |= self.lights.write(gpu, bytemuck::cast_slice(&lights));

        let current = records(&frame.grids);
        let handles: Vec<GridHandle> = frame.grids.iter().map(|grid| grid.handle).collect();
        let contents: Vec<ContentKey> = frame
            .grids
            .iter()
            .map(|grid| (grid.handle, grid.version))
            .collect();
        let keys: Vec<GridKey> = frame
            .grids
            .iter()
            .map(|grid| GridKey {
                handle: grid.handle,
                version: grid.version,
                transform_version: grid.transform_version,
            })
            .collect();
        let contents_changed = contents != self.contents;
        if contents_changed {
            let packed = self.occupancy.pack(&frame.grids);
            replaced |= self
                .voxels
                .write(gpu, bytemuck::cast_slice(&packed.voxel_words));
            replaced |= self.palettes.write(
                gpu,
                bytemuck::cast_slice::<PaletteEntry, u8>(&packed.palettes),
            );
            self.contents = contents.clone();
            self.transmissive = packed.transmissive;
        }

        let mut table = current.clone();
        table.extend(
            handles
                .iter()
                .zip(&current)
                .map(|(handle, record)| self.previous.get(handle).copied().unwrap_or(*record)),
        );
        replaced |= self.grids.write(gpu, bytemuck::cast_slice(&table));

        let placement = frame.world_volume;
        let world = self.prepare_world(gpu, &placement, &keys, &current, &mut replaced);
        let members = self.indexed_members(&current, &placement, world.active);
        let index_changed =
            contents_changed || self.indexed.0 != current || self.indexed.1 != Some(placement);
        if index_changed {
            let mut words = cell_index::build(&current, &members, 0);
            let glass_base = words.len() as u32;
            words.extend(cell_index::build(&current, &self.transmissive, glass_base));
            self.glass = (self.transmissive.len() as u32, glass_base);
            self.index_words = words;
            self.indexed = (current.clone(), Some(placement));
        }
        let density_base = self.index_words.len() as u32;
        let total_bytes = (self.index_words.len() + volume.density.len()) as u64 * 4;
        let grew = self.aux.reserve(gpu, total_bytes);
        if index_changed || grew {
            self.aux
                .write_at(gpu, 0, bytemuck::cast_slice(&self.index_words));
        }
        self.aux.write_at(
            gpu,
            u64::from(density_base) * 4,
            bytemuck::cast_slice(&volume.density),
        );
        replaced |= grew;

        self.drawn = culling::visible_grids(&current, frame.camera.as_ref());
        replaced |= self
            .visible
            .write(gpu, bytemuck::cast_slice(&self.drawn.order));

        let (tiles_x, tiles_y) = Self::cluster_tiles((frame.extent.width, frame.extent.height));
        let light_words = (frame.lights.len() as u32).div_ceil(LIGHTS_PER_WORD).max(1);
        let cluster_bytes = u64::from(tiles_x) * u64::from(tiles_y) * u64::from(light_words) * 4;
        replaced |= self.clusters.reserve(gpu, cluster_bytes);

        self.counts = GridCounts {
            grids: current.len() as u32,
            indexed: members.len() as u32,
            index_base: 0,
            transmissive: self.glass.0,
            transmissive_base: self.glass.1,
            density_base,
            world,
            tile_count_x: tiles_x,
            light_words,
        };
        self.previous = handles.into_iter().zip(current).collect();
        if replaced {
            self.rebind(&gpu.device);
        }
        let uniforms = FrameUniforms::new(
            frame,
            history,
            self.counts,
            volume,
            options.particles_enabled,
            options.profile_rays,
        );
        gpu.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Plans the world volume's work for the frame and describes the volume for
    /// the frame block. `replaced` is set when the buffer was replaced.
    fn prepare_world(
        &mut self,
        gpu: &Gpu,
        placement: &Placement,
        keys: &[GridKey],
        records: &[GridRecord],
        replaced: &mut bool,
    ) -> WorldState {
        let dims = [placement.dims.x, placement.dims.y, placement.dims.z];
        let active = placement.enabled && Cells::fits(gpu, dims);
        if !active {
            self.world.release();
            return WorldState {
                enabled: placement.enabled,
                active: false,
                origin: placement.origin.to_array(),
                dims: [0; 3],
                offsets: [0; 4],
            };
        }
        *replaced |= self.world.prepare(gpu, placement, keys, records);
        WorldState {
            enabled: true,
            active: true,
            origin: placement.origin.to_array(),
            dims,
            offsets: volume::occupancy_offsets(dims),
        }
    }

    /// The grids the cell index lists: those the world volume does not hold
    /// whole, or every grid when no volume is in use, and none when the world
    /// is off.
    fn indexed_members(
        &self,
        records: &[GridRecord],
        placement: &Placement,
        active: bool,
    ) -> Vec<u32> {
        if !placement.enabled {
            return Vec::new();
        }
        (0..records.len() as u32)
            .filter(|&index| !active || !volume::grid_fits(&records[index as usize], placement))
            .collect()
    }
}

/// What the renderer asks of an upload besides the frame.
#[derive(Clone, Copy, Debug)]
pub struct UploadOptions {
    /// Whether the particle image holds particles.
    pub particles_enabled: bool,
    /// Whether the visibility pass counts its rays.
    pub profile_rays: bool,
}
