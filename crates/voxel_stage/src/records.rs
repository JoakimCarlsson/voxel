//! The voxel grid and body components.

use voxel_grid::{Dims, Grid, Material, PALETTE_SIZE, default_material};
use voxel_render::frame::{Color, Material as FrameMaterial};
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

/// A voxel grid with the palette the renderer reads it with.
#[derive(Clone, Debug)]
pub struct GridEntry {
    /// The voxels.
    pub grid: Grid,
    /// The palette converted for the frame.
    pub(crate) palette: Vec<FrameMaterial>,
    /// The grid version the palette was converted at.
    pub(crate) palette_version: u64,
}

impl GridEntry {
    /// Wraps a grid.
    pub fn new(grid: Grid) -> Self {
        let mut entry = Self {
            grid,
            palette: Vec::new(),
            palette_version: 0,
        };
        entry.refresh_palette();
        entry
    }

    /// Converts the palette again when the grid changed.
    pub(crate) fn refresh_palette(&mut self) {
        if self.palette_version == self.grid.version() && !self.palette.is_empty() {
            return;
        }
        self.palette = self.grid.palette().iter().map(frame_material).collect();
        self.palette_version = self.grid.version();
    }
}

/// How a voxel body is created.
#[derive(Clone, Copy, Debug)]
pub struct VoxelBodyConfig {
    /// The extent of the body's grid.
    pub dims: Dims,
    /// Whether it is fixed, simulated or moved by the game.
    pub kind: BodyKind,
    /// The layer below which voxels are anchored; negative for none.
    pub anchor_below: i32,
}
