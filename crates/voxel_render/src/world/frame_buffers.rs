//! The buffers every world pass binds as group 0, and what keeps them current
//! from one frame to the next.

use std::collections::HashMap;

use crate::cell_index;
use crate::device::Gpu;
use crate::frame::{AmbientSource, GridHandle, RenderFrame, VoxelMemory, WorldVolume as Placement};
use crate::gpu_light::GpuLight;
use crate::grid_table::{GridRecord, GridStore, PALETTE_BYTES, StoreBuffer, StoreChange};
use crate::uniforms::{FrameHistory, FrameUniforms, GridCounts, WorldState};
use crate::world::culling::{self, Visible};
use crate::world::grow_buffer::GrowBuffer;
use crate::world::layout;
use crate::world::particles::ParticleVolume;
use crate::world::sky_volume::SkyVolume;
use crate::world::volume::{self, Cells, GridKey};

/// Side in pixels of a tile of the light clusters.
pub const CLUSTER_TILE: u32 = 8;

/// Lights one word of a cluster holds.
const LIGHTS_PER_WORD: u32 = 32;

/// Side of the cloud shadow map and the cover map in texels.
const MAP_SIZE: u32 = 256;

/// The record foliage surfaces name as their grid: an empty grid at rest at
/// the origin, so their face normals are world axes and they reproject as
/// still. It follows the grids of the frame in both halves of the grid table.
const FOLIAGE_RECORD: GridRecord = GridRecord {
    origin: [0.0; 3],
    voxel_word_offset: 0,
    dims: [0; 3],
    palette_offset: 0,
    basis_x: [1.0, 0.0, 0.0],
    inverse_x: 1.0,
    basis_y: [0.0, 1.0, 0.0],
    inverse_y: 1.0,
    basis_z: [0.0, 0.0, 1.0],
    inverse_z: 1.0,
    dissolve: 0,
    padding: [0; 3],
};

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

/// A grow buffer the grid store writes into, with the device it writes through.
struct Target<'a> {
    /// The buffer.
    buffer: &'a mut GrowBuffer,
    /// The device.
    gpu: &'a Gpu,
}

impl StoreBuffer for Target<'_> {
    /// The largest size the device lets the buffer have.
    fn limit_bytes(&self) -> u64 {
        self.buffer.limit()
    }

    /// Grows the buffer, keeping its contents.
    fn reserve_bytes(&mut self, bytes: u64) -> bool {
        self.buffer.reserve_keeping(self.gpu, bytes)
    }

    /// Writes `bytes` at byte `offset`.
    fn write_bytes(&mut self, offset: u64, bytes: &[u8]) {
        self.buffer.write_at(self.gpu, offset, bytes);
    }
}

/// The frame block, lights, grids and cell indexes, and the bind group over them.
pub struct FrameBuffers {
    /// The frame block.
    uniforms: wgpu::Buffer,
    /// The lights.
    lights: GrowBuffer,
    /// The grid records and the foliage record, then the same of the previous frame.
    grids: GrowBuffer,
    /// The voxels and occupancy of every grid.
    voxels: GrowBuffer,
    /// The palettes of every grid.
    palettes: GrowBuffer,
    /// The shadow cell index, then the smoke densities.
    aux: GrowBuffer,
    /// The grids the primary pass draws, by grid table index.
    visible: GrowBuffer,
    /// The lights that reach each tile of the screen, one bit per light.
    clusters: GrowBuffer,
    /// The grid id of every cell of the world, and its occupancy levels.
    world: Cells,
    /// The share of the sky's ambient light that reaches each cell around the camera.
    sky: SkyVolume,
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
    /// Where every grid's voxels and palette live, kept between frames.
    store: GridStore,
    /// The grids of the frame before, in table order.
    previous_handles: Vec<GridHandle>,
    /// The records of the frame before, in table order.
    previous_records: Vec<GridRecord>,
    /// The grid table as the grid buffer holds it, so that an upload writes
    /// only the records that changed.
    table: Vec<GridRecord>,
    /// The layouts the shadow cell indexes were built from.
    indexed: cell_index::Layouts,
    /// The shadow cell indexes as built.
    index_words: Vec<u32>,
    /// How many grids the indexes hold and where.
    counts: GridCounts,
    /// The grids the last upload drew.
    drawn: Visible,
    /// How full the voxel buffer was after the last upload.
    memory: VoxelMemory,
    /// Whether the last upload left grids out for want of room, which is
    /// reported once until every grid fits again.
    refusing: bool,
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
            sky: SkyVolume::new(gpu, &layout),
            cloud_shadow: map_texture(device, "cloud shadow", MAP_SIZE),
            cover: map_texture(device, "cover map", MAP_SIZE),
            blank: map_texture(device, "blank map", 1),
            layout,
            group: Self::placeholder(device),
            blank_group: Self::placeholder(device),
            uniforms,
            store: GridStore::default(),
            previous_handles: Vec::new(),
            previous_records: Vec::new(),
            table: Vec::new(),
            indexed: cell_index::Layouts::default(),
            index_words: Vec::new(),
            counts: GridCounts::default(),
            drawn: Visible::default(),
            memory: VoxelMemory::default(),
            refusing: false,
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
            (11, self.sky.buffer()),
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

    /// How full the voxel buffer was after the last upload.
    pub fn voxel_memory(&self) -> VoxelMemory {
        self.memory
    }

    /// Records how full the voxel buffer is after a store update of `change`,
    /// and says on the standard error that grids were left out, once until
    /// every grid fits again.
    fn note_memory(&mut self, change: &StoreChange) {
        let used_bytes = self.store.voxel_bytes();
        self.memory = VoxelMemory {
            used_bytes,
            limit_bytes: self.voxels.limit(),
            needed_bytes: used_bytes.saturating_add(change.refused_bytes),
            refused_grids: change.refused,
        };
        let refusing = change.refused > 0;
        if refusing && !self.refusing {
            eprintln!(
                "voxel: {} grids are not drawn: the voxels of the scene's grids need {} bytes in one GPU buffer, {} are in use and the limit of this GPU is {} bytes (a grid also needs one of {} palettes); they are drawn when room frees up",
                change.refused,
                self.memory.needed_bytes,
                used_bytes,
                self.memory.limit_bytes,
                self.palettes.limit() / PALETTE_BYTES,
            );
        }
        self.refusing = refusing;
    }

    /// The world volume.
    pub fn world(&self) -> &Cells {
        &self.world
    }

    /// The sky light volume.
    pub fn sky(&self) -> &SkyVolume {
        &self.sky
    }

    /// The index of the grid record foliage surfaces name: the one after the
    /// grids of the last upload.
    pub fn foliage_grid(&self) -> u32 {
        self.counts.grids.saturating_sub(1)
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
    /// densities, the grids to draw, the sky light volume's work and the frame
    /// block. The sky light volume follows the camera while the ambient light
    /// is the sky's and rays trace the world, and is off otherwise. A grid the
    /// voxel or palette buffer has no room for within the device's limit is
    /// left out of the grid table and of everything built from it, so it is
    /// neither drawn nor traced until it fits.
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

        let (slots, change) = self.store.update(
            &frame.grids,
            &mut Target {
                buffer: &mut self.voxels,
                gpu,
            },
            &mut Target {
                buffer: &mut self.palettes,
                gpu,
            },
        );
        replaced |= change.replaced;
        self.note_memory(&change);
        let mut handles: Vec<GridHandle> = Vec::with_capacity(slots.len());
        let mut keys: Vec<GridKey<'_>> = Vec::with_capacity(slots.len());
        let mut current: Vec<GridRecord> = Vec::with_capacity(slots.len());
        for (grid, slot) in frame.grids.iter().zip(slots) {
            let Some(record) = slot else {
                continue;
            };
            handles.push(grid.handle);
            keys.push(GridKey {
                handle: grid.handle,
                version: grid.version,
                transform_version: grid.transform_version,
                changed: grid.changed,
                changed_since: grid.changed_since,
            });
            current.push(record);
        }

        let mut table = current.clone();
        table.push(FOLIAGE_RECORD);
        let mut places: Option<HashMap<GridHandle, usize>> = None;
        table.extend(
            handles
                .iter()
                .zip(&current)
                .enumerate()
                .map(|(place, (handle, record))| {
                    let before = if self.previous_handles.get(place) == Some(handle) {
                        Some(place)
                    } else {
                        places
                            .get_or_insert_with(|| {
                                self.previous_handles
                                    .iter()
                                    .enumerate()
                                    .map(|(place, handle)| (*handle, place))
                                    .collect()
                            })
                            .get(handle)
                            .copied()
                    };
                    before.map_or(*record, |place| self.previous_records[place])
                }),
        );
        table.push(FOLIAGE_RECORD);
        replaced |= self.grids.write_changed(
            gpu,
            bytemuck::cast_slice(&table),
            bytemuck::cast_slice(&self.table),
            size_of::<GridRecord>(),
        );
        self.table = table;

        let placement = frame.world_volume;
        let world = self.prepare_world(gpu, &placement, &keys, &current, &mut replaced);
        let members = self.indexed_members(&current, &placement, world.active);
        let camera = frame.camera.as_ref().map(|camera| camera.position);
        let layouts = cell_index::layouts(&current, &members, camera);
        let index_changed = layouts != self.indexed;
        if index_changed {
            self.index_words = cell_index::build(&layouts);
            self.indexed = layouts;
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

        let sky_center = camera
            .filter(|_| world.enabled && frame.environment.ambient_source == AmbientSource::Sky);
        let changed = self.world.changed().filter(|_| world.active);
        let sky = self.sky.prepare(gpu, sky_center, changed);

        self.counts = GridCounts {
            grids: current.len() as u32 + 1,
            indexed: members.len() as u32,
            index_base: 0,
            density_base,
            world,
            sky,
            tile_count_x: tiles_x,
            light_words,
        };
        self.previous_handles = handles;
        self.previous_records = current;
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
        keys: &[GridKey<'_>],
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
                offsets: [0; volume::UNIFORM_LEVELS],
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
    /// is off. A grid whose fade keeps it out of secondary rays is not listed.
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
            .filter(|&index| {
                let record = &records[index as usize];
                record.casts() && (!active || !volume::grid_fits(record, placement))
            })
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
