//! Times the structure of a building the size of a ten storey tenement: how
//! long the frame of blocks takes to read from the voxels, how long its
//! first equilibrium takes to find, and how long it takes to find again
//! after parts of the ground floor are taken out.
//!
//! Run with `cargo run --release -p voxel_grid --example structure_bench`.

use std::time::Instant;

use voxel_grid::{
    CellBox, Coord, Dims, Grid, Hold, MaterialType, Settling, Structure, default_material,
    material_band_first,
};
use voxel_math::Vec3;

/// The extent of the building in cells.
const DIMS: [u32; 3] = [360, 240, 208];

/// Cells from one floor to the next.
const STOREY: u32 = 30;

/// Cells from one inner wall to the next.
const ROOM: u32 = 48;

/// Fills a box of a grid with a material, the box cut to the grid.
fn fill(grid: &mut Grid, min: [u32; 3], max: [u32; 3], material: u8) {
    let cells = CellBox {
        min: Coord {
            x: min[0],
            y: min[1],
            z: min[2],
        },
        max: Coord {
            x: max[0].min(DIMS[0] - 1),
            y: max[1].min(DIMS[1] - 1),
            z: max[2].min(DIMS[2] - 1),
        },
    };
    if grid.fill(cells, material).is_err() {
        eprintln!("a box lies outside the grid: {min:?} {max:?}");
    }
}

/// A hollow building: outer walls of brick three cells thick, floors of
/// concrete two cells thick every [`STOREY`] cells, and inner walls of
/// plaster two cells thick every [`ROOM`] cells both ways.
fn building() -> Option<Grid> {
    let palette: Vec<_> = (0..=255u8).map(default_material).collect();
    let dims = Dims {
        x: DIMS[0],
        y: DIMS[1],
        z: DIMS[2],
    };
    let mut grid = Grid::new(dims, Vec3::ZERO, &palette).ok()?;
    let brick = material_band_first(MaterialType::Brick);
    let concrete = material_band_first(MaterialType::Concrete);
    let plaster = material_band_first(MaterialType::Plaster);
    let top = [DIMS[0] - 1, DIMS[1] - 1, DIMS[2] - 1];
    for x in (0..DIMS[0]).step_by(ROOM as usize) {
        fill(&mut grid, [x, 0, 0], [x + 1, top[1], top[2]], plaster);
    }
    for z in (0..DIMS[2]).step_by(ROOM as usize) {
        fill(&mut grid, [0, 0, z], [top[0], top[1], z + 1], plaster);
    }
    for y in (0..DIMS[1]).step_by(STOREY as usize) {
        fill(&mut grid, [0, y, 0], [top[0], y + 1, top[2]], concrete);
    }
    fill(&mut grid, [0, 0, 0], [2, top[1], top[2]], brick);
    fill(&mut grid, [top[0] - 2, 0, 0], top, brick);
    fill(&mut grid, [0, 0, 0], [top[0], top[1], 2], brick);
    fill(&mut grid, [0, 0, top[2] - 2], top, brick);
    Some(grid)
}

/// Works on a structure until it settles or breaks, and prints how many
/// calls that took and how long, under `label`.
fn settle(structure: &mut Structure, grid: &Grid, label: &str) -> Settling {
    let started = Instant::now();
    let mut calls = 0;
    let mut longest = 0.0_f64;
    loop {
        let call = Instant::now();
        let found = structure.settle(grid.clone());
        longest = longest.max(call.elapsed().as_secs_f64() * 1000.0);
        calls += 1;
        if found != Settling::Working {
            let size = structure.size();
            println!(
                "{label}: {:.1} ms in {calls} calls, longest {longest:.1} ms, {} blocks of {} \
                 cells, {} bonds, {}",
                started.elapsed().as_secs_f64() * 1000.0,
                size.nodes,
                size.block,
                size.bonds,
                match &found {
                    Settling::Broken(_) => "broke".to_owned(),
                    _ => "holds".to_owned(),
                }
            );
            return found;
        }
    }
}

/// Builds the building, settles it, then takes out more and more of the
/// ground floor and settles it again each time.
fn main() {
    let Some(mut grid) = building() else {
        eprintln!("the building could not be made");
        return;
    };
    let hold = Hold {
        below: 0,
        sides: false,
        gravity: Vec3::new(0.0, -9.81, 0.0),
    };
    let mut structure = Structure::new(&grid, hold);
    settle(&mut structure, &grid, "as built");
    fill(&mut grid, [100, 2, 0], [130, 25, 10], 0);
    settle(&mut structure, &grid, "a hole in the front wall");
    for step in 1..=6 {
        let reach = step * 55;
        fill(&mut grid, [0, 2, 0], [reach, 25, DIMS[2] - 1], 0);
        let mut rounds = 0;
        while let Settling::Broken(severance) = settle(
            &mut structure,
            &grid,
            &format!("ground floor gone to x {reach}, round {rounds}"),
        ) {
            let mut cells = Vec::new();
            severance.cells(&grid, &mut cells);
            for cell in cells {
                if grid.set(cell, 0).is_err() {
                    eprintln!("a broken voxel lies outside the grid");
                }
            }
            rounds += 1;
            if rounds > 40 {
                break;
            }
        }
    }
}
