//! The collision data of a voxel grid: solid cells, open faces, materials and
//! mass.

use voxel_physics::material::Material;
use voxel_physics::voxels::{OPEN_FACES, PALETTE_SIZE, SOLID};

use crate::support::{CELL, SOLID_ID, collision, materials, physical};

/// The open faces of a solid block are the ones that touch empty space or the
/// edge of the grid; a cell inside has none.
#[test]
fn open_faces_mark_the_shell() {
    let block = collision([3, 3, 3], vec![SOLID_ID; 27]);
    assert_eq!(block.flags_at(1, 1, 1), SOLID, "the middle cell is closed");
    let face = block.flags_at(1, 1, 0);
    assert_eq!(
        face & OPEN_FACES,
        1 << 4,
        "a face cell opens only its own face"
    );
    let corner = block.flags_at(0, 0, 0);
    assert_eq!(
        (corner & OPEN_FACES).count_ones(),
        3,
        "a corner opens three faces"
    );
    assert_eq!(block.flags_at(-1, 0, 0), 0, "outside the grid is empty");
    assert_eq!(block.solid_count(), 27);
}

/// A hole in a block opens the faces of the cells around it.
#[test]
fn a_hole_opens_its_neighbours() {
    let mut ids = vec![SOLID_ID; 27];
    ids[13] = 0;
    let block = collision([3, 3, 3], ids);
    assert_eq!(block.flags_at(1, 1, 1), 0);
    assert_eq!(
        block.flags_at(0, 1, 1) & 2,
        2,
        "the cell left of the hole opens +x"
    );
    assert_eq!(block.solid_count(), 26);
}

/// Ids that are not physical are not solid and have no faces.
#[test]
fn unphysical_ids_are_empty() {
    let mut table = physical();
    table[usize::from(SOLID_ID)] = false;
    let block = voxel_physics::voxels::VoxelCollision::new(
        [2, 2, 2],
        CELL,
        vec![SOLID_ID; 8],
        &table,
        &materials(),
    );
    assert_eq!(block.solid_count(), 0);
    assert_eq!(block.flags_at(0, 0, 0), 0);
}

/// A cube of one material weighs its density times its volume, balances at its
/// middle and has the inertia of a solid cube.
#[test]
fn a_solid_cube_has_the_mass_of_a_cube() {
    let cube = collision([4, 4, 4], vec![SOLID_ID; 64]);
    let mass = cube.mass();
    let side = 4.0 * CELL;
    let expected = 1000.0 * side * side * side;
    assert!(
        (mass.mass - expected).abs() < 1e-3,
        "{} against {expected}",
        mass.mass
    );
    assert!(
        mass.center.length() < 1e-5,
        "the centre is the middle of the grid"
    );
    let inertia = expected * side * side / 6.0;
    assert!((mass.inertia.x.x - inertia).abs() < inertia * 1e-3);
    assert!((mass.inertia.y.y - inertia).abs() < inertia * 1e-3);
    assert!((mass.inertia.z.z - inertia).abs() < inertia * 1e-3);
    assert!(
        mass.inertia.x.y.abs() < 1e-4,
        "a cube has no products of inertia"
    );
}

/// The centre of mass leans towards the denser half.
#[test]
fn the_centre_of_mass_follows_the_density() {
    let mut table = materials();
    table[70] = Material {
        density: 3000.0,
        ..Material::default()
    };
    let mut ids = vec![SOLID_ID; 8];
    for z in 0..2_usize {
        for y in 0..2_usize {
            ids[1 + 2 * (y + 2 * z)] = 70;
        }
    }
    let block =
        voxel_physics::voxels::VoxelCollision::new([2, 2, 2], CELL, ids, &physical(), &table);
    let center = block.mass().center;
    assert!(
        center.x > 0.01,
        "the dense +x half pulls the centre, got {}",
        center.x
    );
    assert!(center.y.abs() < 1e-5 && center.z.abs() < 1e-5);
    let total = (4.0 * 1000.0 + 4.0 * 3000.0) * CELL * CELL * CELL;
    assert!((block.mass().mass - total).abs() < 1e-3);
}

/// Cell centres and the cell that holds a point are inverse of each other.
#[test]
fn cells_and_points_agree() {
    let block = collision([5, 3, 4], vec![SOLID_ID; 60]);
    for cell in [[0, 0, 0], [4, 2, 3], [2, 1, 2]] {
        let center = block.cell_center(cell[0], cell[1], cell[2]);
        assert_eq!(block.cell_of(center), cell);
    }
    let half = block.half_extents();
    assert!((half.x - 0.25).abs() < 1e-6 && (half.y - 0.15).abs() < 1e-6);
    assert_eq!(block.dims(), [5, 3, 4]);
    assert_eq!(PALETTE_SIZE, 256);
}

/// Collision data patched where a box of cells changed is the data built
/// from the changed cells from nothing, whatever the box clears, fills or
/// repaints and wherever it lies in the grid.
#[test]
fn patched_data_is_the_data_built_anew() {
    let dims = [13_u32, 9, 11];
    let count = (dims[0] * dims[1] * dims[2]) as usize;
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |limit: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % u64::from(limit)) as u32
    };
    let mut ids = vec![SOLID_ID; count];
    let mut current = collision(dims, ids.clone());
    for round in 0..200 {
        let mut low = [0_u32; 3];
        let mut high = [0_u32; 3];
        for axis in 0..3 {
            let a = next(dims[axis]);
            let b = (a + next(4)).min(dims[axis] - 1);
            low[axis] = a;
            high[axis] = b;
        }
        let fill = [0, 0, 3, SOLID_ID, SOLID_ID + 7][next(5) as usize];
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    ids[(x + dims[0] * (y + dims[1] * z)) as usize] = fill;
                }
            }
        }
        let boxes = [(low, high), ([0, 0, 0], [0, 0, 0])];
        let changed = &boxes[..1 + (round % 2) as usize];
        if changed.len() == 2 {
            ids[0] = fill;
        }
        current.patch(&ids, &physical(), &materials(), changed);
        let anew = collision(dims, ids.clone());
        assert!(
            current.same_cells(&anew),
            "round {round}: {low:?} to {high:?} with {fill}"
        );
        assert_eq!(current.mass(), anew.mass(), "round {round}");
    }
}
