//! The buffers every world pass binds as group 0, and what keeps them current
//! from one frame to the next.

use crate::cell_index;
use crate::device::Gpu;
use crate::frame::{AmbientSource, GridHandle, RenderFrame, VoxelMemory, WorldVolume as Placement};
use crate::gpu_light::GpuLight;
use crate::grid_table::{GridRecord, GridStore, PALETTE_BYTES, Packed, StoreBuffer, StoreChange};
use crate::uniforms::{FrameHistory, FrameUniforms, GridCounts, WorldState};
use crate::world::culling::{self, Visible};
use crate::world::grow_buffer::GrowBuffer;
use crate::world::joined;
use crate::world::particles::ParticleVolume;
use crate::world::scatter::{Scatter, Staged};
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

/// Bytes of a chunk of the staging belt.
const BELT_CHUNK_BYTES: u64 = 1 << 20;

/// The most bytes of one write that goes through the staging belt; a larger
/// one is handed to the queue, which gives it a staging buffer of its own.
const BELT_WRITE_BYTES: usize = 1 << 18;

/// The staging belt the many small writes of an upload go through: the
/// voxels of the pieces a blast makes, and the layers of the boxes of a
/// large grid that changed. The queue makes a staging buffer for every
/// write it is handed, which costs more than the write when there are
/// thousands of them in a frame; the belt copies them into chunks it keeps.
struct Staging {
    /// The belt.
    belt: wgpu::util::StagingBelt,
    /// The encoder that carries the copies of the upload in progress, once
    /// a write went through the belt.
    encoder: Option<wgpu::CommandEncoder>,
}

impl Staging {
    /// A belt on `device` with nothing written.
    fn new(device: &wgpu::Device) -> Self {
        Self {
            belt: wgpu::util::StagingBelt::new(device.clone(), BELT_CHUNK_BYTES),
            encoder: None,
        }
    }

    /// Copies `bytes` to `offset` of `buffer` through the belt.
    fn write(&mut self, gpu: &Gpu, buffer: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) else {
            return;
        };
        let encoder = self.encoder.get_or_insert_with(|| {
            gpu.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("voxel uploads"),
                })
        });
        self.belt
            .write_buffer(encoder, buffer, offset, size)
            .copy_from_slice(bytes);
    }

    /// Submits the copies of the upload in progress, when there are any.
    /// The chunks come back to the belt once the GPU has read them.
    fn submit(&mut self, gpu: &Gpu) {
        if let Some(encoder) = self.encoder.take() {
            self.belt.finish_and_recall_on_submit(&encoder);
            gpu.queue.submit([encoder.finish()]);
        }
    }
}

/// A grow buffer the grid store grows and writes into through the queue,
/// with the device it writes through.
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

    /// Writes `bytes` at byte `offset` through the queue.
    fn write_bytes(&mut self, offset: u64, bytes: &[u8]) {
        self.buffer.write_at(self.gpu, offset, bytes);
    }
}

/// Bytes of voxels an upload has to copy from which it copies them on a
/// thread of its own, beside the rest of the upload: a hole blown out of a
/// building is megabytes of voxels, which take as long to copy as the rest
/// of the upload takes.
const BESIDE_BYTES: usize = 1 << 19;
/// Grids of a frame from which its grid table and the grids in view are
/// worked out on a thread of their own, beside the world volume and the cell
/// index: with fewer, starting the thread costs what it saves.
const BESIDE_GRIDS: usize = 1024;

/// The grid table of a frame: the records of its grids, in the order of
/// `handles`, and the foliage record, then the records the same grids had
/// in the frame before, `previous` its handles and records in its own
/// order, and the foliage record again. A grid that was not in the frame
/// before has its record of this frame in both halves, so it reads as not
/// having moved. The places of the frame before are looked up by handle
/// index, and only once a grid is not where it was.
fn grid_table(
    handles: &[GridHandle],
    current: &[GridRecord],
    previous: (&[GridHandle], &[GridRecord]),
) -> Vec<GridRecord> {
    let mut table = Vec::with_capacity(2 * current.len() + 2);
    table.extend_from_slice(current);
    table.push(FOLIAGE_RECORD);
    let mut places: Vec<u32> = Vec::new();
    let mut listed = false;
    for (place, (handle, record)) in handles.iter().zip(current).enumerate() {
        let before = if previous.0.get(place) == Some(handle) {
            Some(place)
        } else {
            if !listed {
                listed = true;
                for (place, handle) in previous.0.iter().enumerate() {
                    let index = handle.index as usize;
                    if places.len() <= index {
                        places.resize(index + 1, 0);
                    }
                    places[index] = place as u32 + 1;
                }
            }
            places
                .get(handle.index as usize)
                .and_then(|&place| (place as usize).checked_sub(1))
                .filter(|&place| previous.0.get(place) == Some(handle))
        };
        table.push(
            before
                .and_then(|place| previous.1.get(place))
                .copied()
                .unwrap_or(*record),
        );
    }
    table.push(FOLIAGE_RECORD);
    table
}

/// What the voxels of the grids are written through while the rest of an
/// upload goes on: the voxel buffer, which is not grown meanwhile, the belt,
/// and the rows that are packed for the scatter pass.
struct Writer<'a> {
    /// The voxel buffer.
    buffer: wgpu::Buffer,
    /// Its size in bytes.
    capacity: u64,
    /// The device.
    gpu: &'a Gpu,
    /// The belt the small writes go through, when there is one.
    staging: Option<Staging>,
    /// The rows of the large grids that changed.
    packed: Packed,
}

impl StoreBuffer for Writer<'_> {
    /// The size of the buffer, which is all it may hold here.
    fn limit_bytes(&self) -> u64 {
        self.capacity
    }

    /// Nothing: the buffer was grown before the writes began.
    fn reserve_bytes(&mut self, _bytes: u64) -> bool {
        false
    }

    /// Writes `bytes` at byte `offset`: whole words of at most
    /// [`BELT_WRITE_BYTES`] through the belt when there is one, and anything
    /// else through the queue. A write that would end past the buffer is
    /// dropped whole.
    fn write_bytes(&mut self, offset: u64, bytes: &[u8]) {
        let inside = offset
            .checked_add(bytes.len() as u64)
            .is_some_and(|end| end <= self.capacity);
        if !inside || bytes.is_empty() {
            return;
        }
        let words = offset.is_multiple_of(4) && bytes.len().is_multiple_of(4);
        match &mut self.staging {
            Some(staging) if words && bytes.len() <= BELT_WRITE_BYTES => {
                staging.write(self.gpu, &self.buffer, offset, bytes);
            }
            _ => self.gpu.queue.write_buffer(&self.buffer, offset, bytes),
        }
    }

    /// The rows the scatter pass puts in place.
    fn packed(&mut self) -> Option<&mut Packed> {
        Some(&mut self.packed)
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
    /// The belt the small writes of the voxel buffer go through; none only
    /// while an upload has it.
    staging: Option<Staging>,
    /// The pass that puts the packed rows of an upload in the voxel buffer.
    scatter: Scatter,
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
    /// Room the build of the indexes counts in.
    index_counts: Vec<u32>,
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
    /// Creates empty buffers behind a group of `layout`, the layout of
    /// group 0. The passes of the world volume and of the sky light volume
    /// are built side by side, the second on a thread of its own.
    pub fn new(gpu: &Gpu, layout: wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniforms"),
            size: size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (world, sky) = std::thread::scope(|scope| {
            let sky = scope.spawn(|| SkyVolume::new(gpu, &layout));
            (Cells::new(gpu, &layout), joined(sky))
        });
        let mut buffers = Self {
            lights: GrowBuffer::new(device, "lights"),
            grids: GrowBuffer::new(device, "grids"),
            voxels: GrowBuffer::new(device, "voxels"),
            palettes: GrowBuffer::new(device, "palettes"),
            aux: GrowBuffer::new(device, "auxiliary words"),
            visible: GrowBuffer::new(device, "visible grids"),
            clusters: GrowBuffer::new(device, "light clusters"),
            world,
            sky,
            cloud_shadow: map_texture(device, "cloud shadow", MAP_SIZE),
            cover: map_texture(device, "cover map", MAP_SIZE),
            blank: map_texture(device, "blank map", 1),
            layout,
            group: Self::placeholder(device),
            blank_group: Self::placeholder(device),
            uniforms,
            store: GridStore::default(),
            staging: Some(Staging::new(device)),
            scatter: Scatter::new(device),
            previous_handles: Vec::new(),
            previous_records: Vec::new(),
            table: Vec::new(),
            indexed: cell_index::Layouts::default(),
            index_words: Vec::new(),
            index_counts: Vec::new(),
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
    /// densities, the grids to draw and the sky light volume's work; the
    /// frame block follows with [`FrameBuffers::write_uniforms`]. The sky
    /// light volume follows the camera while the ambient light
    /// is the sky's and rays trace the world, and is off otherwise. A grid the
    /// voxel or palette buffer has no room for within the device's limit is
    /// left out of the grid table and of everything built from it, so it is
    /// neither drawn nor traced until it fits.
    pub fn upload(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>, volume: &ParticleVolume) {
        let mut replaced = false;
        let lights: Vec<GpuLight> = frame.lights.iter().map(GpuLight::from).collect();
        replaced |= self.lights.write(gpu, bytemuck::cast_slice(&lights));
        let (slots, change, pending) = self.store.plan(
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
        let beside = pending.bytes() >= BESIDE_BYTES;
        let mut store = std::mem::take(&mut self.store);
        let mut writer = Writer {
            buffer: self.voxels.buffer().clone(),
            capacity: self.voxels.capacity(),
            gpu,
            staging: self.staging.take(),
            packed: Packed::default(),
        };
        let grids = &frame.grids;
        let write = move || {
            store.write(grids, pending, &mut writer);
            let staged = Staged::of(gpu, &writer.packed);
            (store, writer.staging, staged)
        };
        let (store, staging, staged) = std::thread::scope(|scope| {
            if beside {
                let writing = scope.spawn(write);
                self.upload_rest(gpu, frame, volume, slots, replaced);
                writing
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            } else {
                let written = write();
                self.upload_rest(gpu, frame, volume, slots, replaced);
                written
            }
        });
        self.store = store;
        self.staging = staging;
        if let Some(staging) = &mut self.staging {
            staging.submit(gpu);
        }
        if let Some(staged) = staged {
            self.scatter.run(gpu, self.voxels.buffer(), &staged);
        }
    }

    /// The part of an upload that follows the places of the grids in the
    /// voxel buffer: the grid table, the world volume, the cell index, the
    /// grids in view and the bind group. It touches neither the grid store
    /// nor the voxels, which may be written meanwhile. From
    /// [`BESIDE_GRIDS`] grids on, the grid table and the grids in view,
    /// which follow from the records alone, are worked out on a thread of
    /// their own beside the world volume and the cell index.
    fn upload_rest(
        &mut self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        volume: &ParticleVolume,
        slots: Vec<Option<GridRecord>>,
        mut replaced: bool,
    ) {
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

        let previous_handles = std::mem::take(&mut self.previous_handles);
        let previous_records = std::mem::take(&mut self.previous_records);
        let camera = frame.camera.as_ref().map(|camera| camera.position);
        let from_records = || {
            (
                grid_table(&handles, &current, (&previous_handles, &previous_records)),
                culling::visible_grids(&current, frame.camera.as_ref()),
            )
        };
        let (table, drawn, world, members, density_base) = std::thread::scope(|scope| {
            let beside = (current.len() >= BESIDE_GRIDS).then(|| scope.spawn(from_records));
            let placement = Cells::fitted(gpu, &frame.world_volume);
            let world = self.prepare_world(gpu, &placement, &keys, &current, &mut replaced);
            let members = self.indexed_members(&current, &placement, world.active);
            let layouts = cell_index::layouts(&current, &members, camera);
            let index_changed = layouts != self.indexed;
            if index_changed {
                cell_index::build(&layouts, &mut self.index_words, &mut self.index_counts);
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
            let (table, drawn) = match beside {
                Some(working) => working
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                None => from_records(),
            };
            (table, drawn, world, members, density_base)
        });
        replaced |= self.grids.write_changed(
            gpu,
            bytemuck::cast_slice(&table),
            bytemuck::cast_slice(&self.table),
            size_of::<GridRecord>(),
        );
        self.table = table;
        self.drawn = drawn;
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
    }

    /// Writes the frame block of the frame the last upload was of. It is
    /// apart from the upload because it holds what the frame before measured,
    /// the exposure, which is known only once that frame is done: the upload
    /// can then be made while the GPU still works on it.
    pub fn write_uniforms(
        &self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        history: &FrameHistory,
        volume: &ParticleVolume,
        options: UploadOptions,
    ) {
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
    /// whole, among them the small grids it keeps out while they move, or
    /// every grid when no volume is in use, and none when the world is off.
    /// A grid whose fade keeps it out of secondary rays is not listed, and
    /// neither is a crumb of at most [`CRUMB_VOXELS`] voxels the volume
    /// keeps out while it moves: a blast throws thousands of them, a ray
    /// that crosses their cloud would try them one by one, and the shadow
    /// of a crumb in flight is not seen. It casts again once it has come to
    /// rest and the volume holds it.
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
                let crumb = record
                    .dims
                    .iter()
                    .map(|&side| u64::from(side))
                    .product::<u64>()
                    <= CRUMB_VOXELS;
                record.casts()
                    && (!active
                        || !volume::grid_fits(record, placement)
                        || (!self.world.holds(index as usize) && !crumb))
            })
            .collect()
    }
}

/// The most voxels, solid or not, of a grid that secondary rays pass through
/// while the world volume keeps it out because it moves.
const CRUMB_VOXELS: u64 = 512;

/// What the renderer asks of an upload besides the frame.
#[derive(Clone, Copy, Debug)]
pub struct UploadOptions {
    /// Whether the particle image holds particles.
    pub particles_enabled: bool,
    /// Whether the visibility pass counts its rays.
    pub profile_rays: bool,
}
