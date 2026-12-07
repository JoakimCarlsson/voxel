//! The collision data of a voxel grid.

use voxel_grid::{Dims, Material, VOXEL_SIZE_METERS};
use voxel_math::select_max;

/// The first palette id that is neither empty nor unphysical.
const FIRST_SOLID: u8 = 9;

/// The number of palette ids.
const PALETTE_IDS: usize = 256;

/// The physics properties of one palette material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColliderMaterial {
    /// The density of the material.
    pub density: f32,
    /// The friction of the material.
    pub friction: f32,
    /// The restitution of the material.
    pub restitution: f32,
    /// The rolling resistance of the material.
    pub rolling_resistance: f32,
}

/// What collides in a grid: its palette ids and what each id is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Collider {
    /// The number of cells along each axis.
    pub dims: [u32; 3],
    /// The edge length of a cell in metres.
    pub size: f32,
    /// The palette id of every cell, x first, then y, then z. Empty when
    /// `changed` names what differs: the host then reads the cells it needs
    /// from the grid, and a grid of millions of cells is not copied for a
    /// chip.
    pub ids: Vec<u8>,
    /// Whether each palette id is a solid material.
    pub physical: Vec<bool>,
    /// The physics properties of each palette id.
    pub materials: Vec<ColliderMaterial>,
    /// The lowest and highest corners of boxes that between them hold every
    /// cell that differs from the cells the body's colliders were last built
    /// from, when that is known: the colliders are then rebuilt around the
    /// boxes instead of from nothing. Empty when it is not known.
    pub changed: Vec<([u32; 3], [u32; 3])>,
}

/// A grid as the colliders are built from it.
#[derive(Clone, Copy, Debug)]
pub struct GridView<'a> {
    /// The extent of the grid.
    pub dims: Dims,
    /// The version of the grid's cells.
    pub version: u64,
    /// The palette id of every cell, x first, then y, then z.
    pub cells: &'a [u8],
    /// The palette.
    pub palette: &'a [Material],
}

/// Whether a palette id is a solid material.
const fn is_solid(id: u8) -> bool {
    id >= FIRST_SOLID
}

/// The largest extent along an axis of a debris grid.
pub(super) const DEBRIS_MAX_EXTENT: u32 = 7;

/// The most solid cells a debris grid holds.
const DEBRIS_MAX_SOLID_CELLS: usize = 50;

/// Whether a grid is small enough to be debris: at most 7 cells along every
/// axis and at most 50 solid cells.
pub fn is_debris(view: &GridView<'_>) -> bool {
    let dims = view.dims;
    dims.x <= DEBRIS_MAX_EXTENT
        && dims.y <= DEBRIS_MAX_EXTENT
        && dims.z <= DEBRIS_MAX_EXTENT
        && view.cells.iter().filter(|&&id| is_solid(id)).count() <= DEBRIS_MAX_SOLID_CELLS
}

/// Collects the materials of a grid, with the given cells.
fn describe(view: &GridView<'_>, ids: Vec<u8>, changed: Vec<([u32; 3], [u32; 3])>) -> Collider {
    let dims = view.dims;
    let materials = (0..PALETTE_IDS)
        .map(|id| {
            let material = view.palette.get(id).copied().unwrap_or_default();
            ColliderMaterial {
                density: select_max(material.density, 0.001),
                friction: select_max(material.friction, 0.0),
                restitution: select_max(material.restitution, 0.0),
                rolling_resistance: select_max(material.rolling_resistance, 0.0),
            }
        })
        .collect();
    Collider {
        dims: [dims.x, dims.y, dims.z],
        size: VOXEL_SIZE_METERS,
        ids,
        physical: (0..PALETTE_IDS).map(|id| is_solid(id as u8)).collect(),
        materials,
        changed,
    }
}

/// Collects the cells and the materials of a grid.
pub fn build(view: &GridView<'_>) -> Collider {
    describe(view, view.cells.to_vec(), Vec::new())
}

/// Collects the materials of a grid whose cells differ from the ones its
/// colliders were built from only inside the boxes of `changed`. The cells
/// are left out.
pub fn build_changed(view: &GridView<'_>, changed: Vec<([u32; 3], [u32; 3])>) -> Collider {
    describe(view, Vec::new(), changed)
}
