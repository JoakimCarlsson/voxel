//! The voxel grid and body components.

use std::sync::Arc;

use voxel_grid::{Dims, Grid, Material, PALETTE_SIZE, default_material};
use voxel_render::frame::{Color, GridFade, Material as FrameMaterial, VoxelBox};
use voxel_scene::BodyKind;

/// The palette a grid starts with: each id's band default.
pub fn default_palette() -> Vec<Material> {
    (0..PALETTE_SIZE)
        .map(|id| default_material(u8::try_from(id).unwrap_or(u8::MAX)))
        .collect()
}

/// Converts a grid material to the frame's material.
pub const fn frame_material(material: &Material) -> FrameMaterial {
    FrameMaterial {
        color: Color::new(material.color.r, material.color.g, material.color.b),
        density: material.density,
        strength: material.strength,
        friction: material.friction,
        restitution: material.restitution,
        rolling_resistance: material.rolling_resistance,
        emissive: material.emissive,
        roughness: material.roughness,
        metallic: material.metallic,
        transmission: material.transmission,
    }
}

/// A voxel grid with the palette the renderer reads it with and how much of
/// it the renderer draws.
#[derive(Clone, Debug)]
pub struct GridEntry {
    /// The voxels.
    pub grid: Grid,
    /// The palette converted for the frame. The pieces destruction cuts from
    /// a grid hold the converted palette of their source while they share its
    /// palette, so a fragment costs its voxels and not two palettes more.
    pub(crate) palette: Arc<Vec<FrameMaterial>>,
    /// The palette version of the grid the palette was converted at.
    pub(crate) palette_version: u64,
    /// How much of the grid the renderer draws: render state only, never saved.
    pub(crate) fade: GridFade,
    /// The occupancy words the renderer keeps beside the voxels, when they
    /// were built ahead of the first frame, with the grid version they hold.
    pub(crate) prebuilt_occupancy: Option<(u64, Vec<u32>)>,
    /// The content version of the grid the latest frame was built at; zero
    /// before the first.
    pub(crate) framed_version: u64,
    /// Boxes that hold every voxel written between `changed_since` and the
    /// version the latest frame was built at, when the grid knew them.
    pub(crate) changed: Vec<VoxelBox>,
    /// The content version `changed` starts from.
    pub(crate) changed_since: u64,
    /// The collision data of the grid at a content version, when it was
    /// worked out ahead of the colliders being brought up to date.
    pub(crate) collision: Option<(u64, Arc<voxel_physics::voxels::VoxelCollision>)>,
    /// The content version at which the collision data of the grid is what
    /// the analysis of its last fracture made; zero for none.
    pub(crate) chained: u64,
    /// The structure of the grid, once the body of the grid is watched and
    /// while no thread is working on it.
    pub(crate) structure: Option<Box<voxel_grid::Structure>>,
    /// Whether the body of the grid is watched: it has a structure, here or
    /// with the thread that works on it.
    pub(crate) watched: bool,
    /// What the structure gave way at that no fracture has severed yet.
    pub(crate) cuts: Vec<voxel_grid::Severance>,
    /// What rests on the body of the grid, once it is watched: the force of
    /// each rigid body that touches it or fell asleep touching it, by the
    /// patch of the grid it presses on, with where it acts, in the frame of
    /// the grid.
    pub(crate) resting: Vec<(voxel_physics::body::RigidHandle, [i32; 3], voxel_grid::Load)>,
    /// The loads the structure of the grid was last worked on with, and the
    /// sum of their forces in newtons.
    pub(crate) pressed: (Vec<voxel_grid::Load>, f32),
}

impl GridEntry {
    /// Wraps a grid, fully there. Its palette is converted for the frame
    /// when the next frame is built.
    pub fn new(grid: Grid) -> Self {
        Self {
            grid,
            palette: Arc::default(),
            palette_version: 0,
            fade: GridFade::OPAQUE,
            prebuilt_occupancy: None,
            framed_version: 0,
            changed: Vec::new(),
            changed_since: 0,
            collision: None,
            chained: 0,
            structure: None,
            watched: false,
            cuts: Vec::new(),
            resting: Vec::new(),
            pressed: (Vec::new(), 0.0),
        }
    }

    /// Notes, for the frame being built, which voxels were written since the
    /// frame before: the renderer then writes those and not the whole grid.
    pub(crate) fn note_frame(&mut self) {
        let version = self.grid.version();
        if self.framed_version == version {
            return;
        }
        self.changed = self
            .grid
            .cells_changed_since(self.framed_version)
            .iter()
            .map(|cells| VoxelBox {
                min: [cells.min.x, cells.min.y, cells.min.z],
                max: [cells.max.x, cells.max.y, cells.max.z],
            })
            .collect();
        self.changed_since = self.framed_version;
        self.framed_version = version;
    }

    /// Wraps a grid, fully there, with the converted palette of the first of
    /// `sources` it shares its palette with, when there is one.
    pub(crate) fn sharing<'a>(grid: Grid, sources: impl IntoIterator<Item = &'a Self>) -> Self {
        let shared = sources
            .into_iter()
            .find_map(|source| source.palette_for(&grid));
        let mut entry = Self::new(grid);
        if let Some(palette) = shared {
            entry.set_converted_palette(palette);
        }
        entry
    }

    /// The converted palette of this entry when it is also that of `grid`:
    /// the two grids hold one palette at one version, and this entry has
    /// converted it.
    pub(crate) fn palette_for(&self, grid: &Grid) -> Option<Arc<Vec<FrameMaterial>>> {
        (self.palette_converted()
            && grid.palette_version() == self.grid.palette_version()
            && grid.shares_palette(&self.grid))
        .then(|| Arc::clone(&self.palette))
    }

    /// Takes a converted palette as that of the grid as it is now.
    pub(crate) fn set_converted_palette(&mut self, palette: Arc<Vec<FrameMaterial>>) {
        self.palette = palette;
        self.palette_version = self.grid.palette_version();
    }

    /// Whether the converted palette is that of the grid as it is now.
    pub(crate) fn palette_converted(&self) -> bool {
        !self.palette.is_empty() && self.palette_version == self.grid.palette_version()
    }

    /// Wraps a grid whose occupancy words, as
    /// [`voxel_render::frame::grid_occupancy`] builds them from its voxels,
    /// were built ahead. They are handed to the frame until the grid changes.
    pub(crate) fn with_occupancy(grid: Grid, occupancy: Vec<u32>) -> Self {
        let mut entry = Self::new(grid);
        entry.prebuilt_occupancy = Some((entry.grid.version(), occupancy));
        entry
    }

    /// The occupancy words built ahead, while they still describe the grid.
    pub(crate) fn occupancy(&self) -> Option<&[u32]> {
        self.prebuilt_occupancy
            .as_ref()
            .filter(|(version, _)| *version == self.grid.version())
            .map(|(_, words)| words.as_slice())
    }

    /// Converts the palette again when the palette of the grid changed.
    pub(crate) fn refresh_palette(&mut self) {
        if self.palette_converted() {
            return;
        }
        self.palette = Arc::new(self.grid.palette().iter().map(frame_material).collect());
        self.palette_version = self.grid.palette_version();
    }
}

/// How a voxel body is created.
#[derive(Clone, Copy, Debug)]
pub struct VoxelBodyConfig {
    /// The extent of the body's grid.
    pub dims: Dims,
    /// Whether it is fixed, simulated or moved by the game.
    pub kind: BodyKind,
    /// The layer at or below which voxels are anchored; negative for none.
    pub anchor_below: i32,
    /// Whether voxels joined to one of the four vertical faces of the grid
    /// are anchored as well, as for terrain that continues in the body beside
    /// it.
    pub anchor_sides: bool,
}
