//! A uniform cell index over a set of grids: for every cell, which grids'
//! padded bounds touch it. Shadow rays walk it to find the grids worth tracing.

use voxel_math::{Vec3, select_max};

use crate::grid_table::{GridRecord, world_bounds};

/// Words of header before the cells: dimensions, cell size and the low corner.
pub const HEADER_WORDS: usize = 8;

/// Smallest edge of a cell in metres.
const MIN_CELL_METERS: f32 = 3.2;

/// Padding added around each grid's bounds in metres.
const PADDING_METERS: f32 = 0.2;

/// Most cells along one axis.
const MAX_CELLS_PER_AXIS: u32 = 128;

/// The cells of one axis a grid's bounds span.
fn cell_range(lower: f32, upper: f32, origin: f32, cell: f32, count: u32) -> (u32, u32) {
    let clamp = |value: f32| {
        let first = ((value - origin) / cell).floor() as i64;
        first.clamp(0, i64::from(count) - 1) as u32
    };
    (clamp(lower), clamp(upper))
}

/// Builds the index of the grids `members` of `records`, for a buffer where it
/// starts at word `base`. Returns nothing for no members.
pub fn build(records: &[GridRecord], members: &[u32], base: u32) -> Vec<u32> {
    if members.is_empty() {
        return Vec::new();
    }
    let padding = Vec3::new(PADDING_METERS, PADDING_METERS, PADDING_METERS);
    let bounds: Vec<(Vec3, Vec3)> = members
        .iter()
        .map(|&index| {
            let (low, high) = world_bounds(&records[index as usize]);
            (low - padding, high + padding)
        })
        .collect();
    let mut low = bounds[0].0;
    let mut high = bounds[0].1;
    for (bound_low, bound_high) in &bounds {
        low = Vec3::new(
            voxel_math::select_min(low.x, bound_low.x),
            voxel_math::select_min(low.y, bound_low.y),
            voxel_math::select_min(low.z, bound_low.z),
        );
        high = Vec3::new(
            select_max(high.x, bound_high.x),
            select_max(high.y, bound_high.y),
            select_max(high.z, bound_high.z),
        );
    }
    let longest = select_max(select_max(high.x - low.x, high.y - low.y), high.z - low.z);
    let cell = select_max(MIN_CELL_METERS, longest / MAX_CELLS_PER_AXIS as f32);
    let cells_along = |extent: f32| ((extent / cell).ceil() as u32).clamp(1, MAX_CELLS_PER_AXIS);
    let dims = [
        cells_along(high.x - low.x),
        cells_along(high.y - low.y),
        cells_along(high.z - low.z),
    ];
    let cell_count = dims[0] as usize * dims[1] as usize * dims[2] as usize;

    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); cell_count];
    for (member, (bound_low, bound_high)) in members.iter().zip(&bounds) {
        let x = cell_range(bound_low.x, bound_high.x, low.x, cell, dims[0]);
        let y = cell_range(bound_low.y, bound_high.y, low.y, cell, dims[1]);
        let z = cell_range(bound_low.z, bound_high.z, low.z, cell, dims[2]);
        for cz in z.0..=z.1 {
            for cy in y.0..=y.1 {
                for cx in x.0..=x.1 {
                    let index = (cz as usize * dims[1] as usize + cy as usize) * dims[0] as usize
                        + cx as usize;
                    lists[index].push(*member);
                }
            }
        }
    }

    let mut words = vec![0u32; HEADER_WORDS + cell_count * 2];
    words[0] = dims[0];
    words[1] = dims[1];
    words[2] = dims[2];
    words[3] = cell.to_bits();
    words[4] = low.x.to_bits();
    words[5] = low.y.to_bits();
    words[6] = low.z.to_bits();
    for (cell_index, list) in lists.iter().enumerate() {
        words[HEADER_WORDS + cell_index * 2] = base + words.len() as u32;
        words[HEADER_WORDS + cell_index * 2 + 1] = list.len() as u32;
        words.extend_from_slice(list);
    }
    words
}
