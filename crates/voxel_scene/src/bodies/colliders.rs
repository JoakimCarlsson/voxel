//! The boxes that cover the solid cells of a voxel grid.

use voxel_grid::{Dims, Material, VOXEL_SIZE_METERS};
use voxel_math::{Vec3, select_max};

/// The first palette id that is neither empty nor unphysical.
const FIRST_SOLID: u8 = 9;

/// A box of equal material, in the grid's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collider {
    /// Half the size along each axis.
    pub half_extents: Vec3,
    /// The centre of the box.
    pub center: Vec3,
    /// The density of the material.
    pub density: f32,
    /// The friction of the material.
    pub friction: f32,
    /// The restitution of the material.
    pub restitution: f32,
    /// The rolling resistance of the material.
    pub rolling_resistance: f32,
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

/// The index of a cell.
const fn index_of(dims: Dims, x: u32, y: u32, z: u32) -> usize {
    x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize)
}

/// Whether every cell of a layer-shaped range is free and of the material.
fn free_run(
    cells: &[u8],
    covered: &[bool],
    material: u8,
    dims: Dims,
    mut cell: impl FnMut() -> Option<(u32, u32, u32)>,
) -> bool {
    let mut valid = true;
    while let Some((x, y, z)) = cell() {
        let next = index_of(dims, x, y, z);
        valid = valid
            && !covered.get(next).copied().unwrap_or(true)
            && cells.get(next) == Some(&material);
    }
    valid
}

/// Covers the solid cells of a grid with boxes, greedily: each box grows along
/// x, then y, then z while the cells it takes are free and of its material.
pub fn build(view: &GridView<'_>) -> Vec<Collider> {
    let dims = view.dims;
    let cells = view.cells;
    let mut covered = vec![false; cells.len()];
    let mut boxes = Vec::new();
    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                let start = index_of(dims, x, y, z);
                let Some(&material) = cells.get(start) else {
                    continue;
                };
                if !is_solid(material) || covered[start] {
                    continue;
                }
                let mut end_x = x;
                while end_x + 1 < dims.x {
                    let next = index_of(dims, end_x + 1, y, z);
                    if covered[next] || cells[next] != material {
                        break;
                    }
                    end_x += 1;
                }
                let mut end_y = y;
                while end_y + 1 < dims.y {
                    let mut test_x = x;
                    let valid = free_run(cells, &covered, material, dims, || {
                        (test_x <= end_x).then(|| {
                            let item = (test_x, end_y + 1, z);
                            test_x += 1;
                            item
                        })
                    });
                    if !valid {
                        break;
                    }
                    end_y += 1;
                }
                let mut end_z = z;
                while end_z + 1 < dims.z {
                    let mut test = (x, y);
                    let valid = free_run(cells, &covered, material, dims, || {
                        (test.1 <= end_y).then(|| {
                            let item = (test.0, test.1, end_z + 1);
                            test.0 += 1;
                            if test.0 > end_x {
                                test = (x, test.1 + 1);
                            }
                            item
                        })
                    });
                    if !valid {
                        break;
                    }
                    end_z += 1;
                }
                for fill_z in z..=end_z {
                    for fill_y in y..=end_y {
                        for fill_x in x..=end_x {
                            covered[index_of(dims, fill_x, fill_y, fill_z)] = true;
                        }
                    }
                }
                let size = VOXEL_SIZE_METERS;
                let half = Vec3::new(
                    (end_x - x + 1) as f32 * size * 0.5,
                    (end_y - y + 1) as f32 * size * 0.5,
                    (end_z - z + 1) as f32 * size * 0.5,
                );
                let center = Vec3::new(
                    (x + end_x + 1) as f32 * size * 0.5,
                    (y + end_y + 1) as f32 * size * 0.5,
                    (z + end_z + 1) as f32 * size * 0.5,
                );
                let material = view
                    .palette
                    .get(usize::from(material))
                    .copied()
                    .unwrap_or_default();
                boxes.push(Collider {
                    half_extents: half,
                    center,
                    density: select_max(material.density, 0.001),
                    friction: select_max(material.friction, 0.0),
                    restitution: select_max(material.restitution, 0.0),
                    rolling_resistance: select_max(material.rolling_resistance, 0.0),
                });
            }
        }
    }
    boxes
}
