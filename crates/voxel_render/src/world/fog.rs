//! The volume of baked sun visibility that fog marches read, refreshed a slab
//! at a time.

use crate::frame::{RenderFrame, VOXEL_SIZE_METERS};

/// Edge of a cell of the volume in metres.
const CELL_METERS: f32 = 0.5;

/// Cells updated per frame at most.
const CELLS_PER_FRAME: u64 = 1 << 20;

/// Frames a full refresh is spread over at most.
const MAX_PHASES: u32 = 8;

/// Most cells along one axis.
const MAX_CELLS_PER_AXIS: u32 = 256;

/// Cells along one axis a compute group covers.
const GROUP_SIZE: u32 = 4;

/// Format of the volume.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// The block the fog shadow and march passes read as `FogShadowVolume`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FogShadowConstants {
    /// World position of the volume's corner.
    pub origin: [f32; 3],
    /// Edge of a cell in metres.
    pub cell: f32,
    /// Size in cells.
    pub dims: [u32; 3],
    /// One when the volume is used.
    pub enabled: u32,
    /// First layer the pass updates.
    pub slice_begin: u32,
    /// Padding to 48 bytes.
    pub reserved: [u32; 3],
}

impl FogShadowConstants {
    /// The volume over the frame's world volume; disabled without fog or a world volume.
    pub fn of(frame: &RenderFrame<'_>) -> Self {
        let fog = &frame.environment.fog;
        let world = &frame.world_volume;
        let dims = [world.dims.x, world.dims.y, world.dims.z];
        if !fog.enabled || fog.density <= 0.0 || !world.enabled || dims.contains(&0) {
            return Self::default();
        }
        let cells = |voxels: u32| {
            ((voxels as f32 * VOXEL_SIZE_METERS / CELL_METERS).ceil() as u32)
                .clamp(1, MAX_CELLS_PER_AXIS)
        };
        Self {
            origin: world.origin.to_array(),
            cell: CELL_METERS,
            dims: dims.map(cells),
            enabled: 1,
            slice_begin: 0,
            reserved: [0; 3],
        }
    }
}

/// The volume's image and how far its refresh has got.
pub struct FogVolume {
    /// A view of the image, which keeps it alive.
    pub view: wgpu::TextureView,
    /// Its size in cells.
    pub dims: [u32; 3],
    /// The first layer group the next refresh covers.
    next_group: u32,
    /// Whether the image has been written at all.
    written: bool,
    /// How many times the image has been replaced.
    pub generation: u32,
}

impl FogVolume {
    /// Creates a volume of a single cell.
    pub fn new(device: &wgpu::Device) -> Self {
        Self::create(device, [1, 1, 1], 0)
    }

    /// Creates a volume of `dims` cells.
    fn create(device: &wgpu::Device, dims: [u32; 3], generation: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fog sun visibility"),
            size: wgpu::Extent3d {
                width: dims[0],
                height: dims[1],
                depth_or_array_layers: dims[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            view,
            dims,
            next_group: 0,
            written: false,
            generation,
        }
    }

    /// Replaces the image when `constants` asks for another size. Returns whether it did.
    pub fn ensure(&mut self, device: &wgpu::Device, constants: &FogShadowConstants) -> bool {
        if constants.enabled == 0 || constants.dims == self.dims {
            return false;
        }
        *self = Self::create(device, constants.dims, self.generation + 1);
        true
    }

    /// Chooses the slab the next refresh covers. Returns the constants to run
    /// it with and how many layer groups it holds, or nothing when the volume is off.
    pub fn next_slab(
        &mut self,
        constants: &FogShadowConstants,
    ) -> Option<(FogShadowConstants, u32)> {
        if constants.enabled == 0 {
            return None;
        }
        let total_groups = constants.dims[2].div_ceil(GROUP_SIZE);
        let cells = u64::from(constants.dims[0])
            * u64::from(constants.dims[1])
            * u64::from(constants.dims[2]);
        let wanted_phases = cells
            .div_ceil(CELLS_PER_FRAME)
            .clamp(1, u64::from(MAX_PHASES)) as u32;
        let phases = if self.written {
            wanted_phases.min(total_groups)
        } else {
            1
        };
        let groups_per_phase = total_groups.div_ceil(phases);
        if self.next_group >= total_groups {
            self.next_group = 0;
        }
        let first = self.next_group;
        let groups = groups_per_phase.min(total_groups - first);
        self.next_group = first + groups;
        self.written = true;
        let mut slab = *constants;
        slab.slice_begin = first * GROUP_SIZE;
        Some((slab, groups))
    }
}
