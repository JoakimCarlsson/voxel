//! Uniform cell indexes over a set of grids: for every cell, which grids'
//! padded bounds touch it. Shadow rays walk them to find the grids worth
//! tracing.
//!
//! One index spans every grid, with cells as large as that takes. In a world
//! much larger than its cells can resolve, a pile of small bodies would land
//! in one cell and every ray through it would test them all, so such a world
//! gets a second, near index of the smallest cells in a box around the
//! camera. Grids wholly inside that box are listed in the near index alone.

use voxel_math::{Vec3, select_max, select_min};

use crate::grid_table::{GridRecord, world_bounds};

/// Words of header before the cells: dimensions, cell size, the low corner
/// and the word the near index starts at, zero when there is none.
pub const HEADER_WORDS: usize = 8;

/// The header word that holds where the near index starts.
const NEAR_WORD: usize = 7;

/// Smallest edge of a cell in metres.
const MIN_CELL_METERS: f32 = 3.2;

/// Padding added around each grid's bounds in metres.
const PADDING_METERS: f32 = 0.2;

/// Most cells along one axis. The index is laid out again, and sent to the
/// device, in every frame in which a grid enters or leaves a cell, which is
/// every frame while fragments fly, so it is kept to tens of thousands of
/// cells; the near index keeps the smallest cells around the camera.
const MAX_CELLS_PER_AXIS: u32 = 48;

/// Cells of the near index along each axis.
const NEAR_CELLS: [u32; 3] = [40, 24, 40];

/// Cells the near index moves by when the camera does, so that it is laid
/// out again only now and then.
const NEAR_SNAP_CELLS: f32 = 4.0;

/// The cells of one axis a grid's bounds span.
fn cell_range(lower: f32, upper: f32, origin: f32, cell: f32, count: u32) -> (u32, u32) {
    let clamp = |value: f32| {
        let first = ((value - origin) / cell).floor() as i64;
        first.clamp(0, i64::from(count) - 1) as u32
    };
    (clamp(lower), clamp(upper))
}

/// Where an index puts its cells and which of them each grid touches. Two
/// frames with equal layouts have equal indices, so a grid that moves without
/// leaving its cells costs no rebuild.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Cells along each axis; zero for an index of nothing.
    dims: [u32; 3],
    /// Edge of a cell in metres.
    cell: f32,
    /// The low corner of the index.
    low: [f32; 3],
    /// The grids listed, as indices into the grid records.
    members: Vec<u32>,
    /// The first and last cell each member touches along X, Y and Z.
    ranges: Vec<[u32; 6]>,
}

impl Layout {
    /// The high corner of the index.
    fn high(&self) -> Vec3 {
        Vec3::new(
            self.low[0] + self.dims[0] as f32 * self.cell,
            self.low[1] + self.dims[1] as f32 * self.cell,
            self.low[2] + self.dims[2] as f32 * self.cell,
        )
    }

    /// Lists a grid by its bounds.
    fn list(&mut self, member: u32, (bound_low, bound_high): (Vec3, Vec3)) {
        let x = cell_range(
            bound_low.x,
            bound_high.x,
            self.low[0],
            self.cell,
            self.dims[0],
        );
        let y = cell_range(
            bound_low.y,
            bound_high.y,
            self.low[1],
            self.cell,
            self.dims[1],
        );
        let z = cell_range(
            bound_low.z,
            bound_high.z,
            self.low[2],
            self.cell,
            self.dims[2],
        );
        self.members.push(member);
        self.ranges.push([x.0, x.1, y.0, y.1, z.0, z.1]);
    }
}

/// The layouts of the two indexes of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layouts {
    /// The index that spans every grid.
    whole: Layout,
    /// The index of small cells around the camera; of nothing when the whole
    /// index already has the smallest cells or there is no camera.
    near: Layout,
}

/// An empty near index around a point: a box of the smallest cells whose
/// corner is snapped, so it stays put while the point moves a little.
fn near_box(center: Vec3) -> Layout {
    let cell = MIN_CELL_METERS;
    let snap = cell * NEAR_SNAP_CELLS;
    let corner =
        |value: f32, cells: u32| ((value - cells as f32 * cell * 0.5) / snap).round() * snap;
    Layout {
        dims: NEAR_CELLS,
        cell,
        low: [
            corner(center.x, NEAR_CELLS[0]),
            corner(center.y, NEAR_CELLS[1]),
            corner(center.z, NEAR_CELLS[2]),
        ],
        members: Vec::new(),
        ranges: Vec::new(),
    }
}

/// Lays out the indexes of the grids `members` of `records` for a camera at
/// `camera`. The layouts of no members are empty.
pub fn layouts(records: &[GridRecord], members: &[u32], camera: Option<Vec3>) -> Layouts {
    if members.is_empty() {
        return Layouts::default();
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
            select_min(low.x, bound_low.x),
            select_min(low.y, bound_low.y),
            select_min(low.z, bound_low.z),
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
    let mut whole = Layout {
        dims: [
            cells_along(high.x - low.x),
            cells_along(high.y - low.y),
            cells_along(high.z - low.z),
        ],
        cell,
        low: low.to_array(),
        members: Vec::with_capacity(members.len()),
        ranges: Vec::with_capacity(members.len()),
    };
    let mut near = match camera {
        Some(center) if cell > MIN_CELL_METERS => near_box(center),
        _ => Layout::default(),
    };
    let near_low = Vec3::from_array(near.low);
    let near_high = near.high();
    for (&member, &(bound_low, bound_high)) in members.iter().zip(&bounds) {
        let touches = near.dims[0] > 0
            && bound_low.x < near_high.x
            && bound_low.y < near_high.y
            && bound_low.z < near_high.z
            && bound_high.x > near_low.x
            && bound_high.y > near_low.y
            && bound_high.z > near_low.z;
        let inside = touches
            && bound_low.x >= near_low.x
            && bound_low.y >= near_low.y
            && bound_low.z >= near_low.z
            && bound_high.x <= near_high.x
            && bound_high.y <= near_high.y
            && bound_high.z <= near_high.z;
        if touches {
            near.list(member, (bound_low, bound_high));
        }
        if !inside {
            whole.list(member, (bound_low, bound_high));
        }
    }
    if near.members.is_empty() {
        near = Layout::default();
    }
    Layouts { whole, near }
}

/// Calls `visit` with the index of every cell a range of cells covers.
fn for_each_cell(dims: [u32; 3], range: &[u32; 6], mut visit: impl FnMut(usize)) {
    for cz in range[4]..=range[5] {
        for cy in range[2]..=range[3] {
            let row = (cz as usize * dims[1] as usize + cy as usize) * dims[0] as usize;
            for cx in range[0]..=range[1] {
                visit(row + cx as usize);
            }
        }
    }
}

/// Appends the index of a layout to `words`, which is the buffer it lives in
/// from its first word. `counts` is room to count in, kept between builds.
fn append(layout: &Layout, words: &mut Vec<u32>, counts: &mut Vec<u32>) {
    let dims = layout.dims;
    let cell_count = dims[0] as usize * dims[1] as usize * dims[2] as usize;
    let base = words.len();
    let table = base + HEADER_WORDS + cell_count * 2;

    counts.clear();
    counts.resize(cell_count, 0);
    for range in &layout.ranges {
        for_each_cell(dims, range, |cell| counts[cell] += 1);
    }
    let entries: usize = counts.iter().map(|count| *count as usize).sum();

    words.resize(table + entries, 0);
    words[base] = dims[0];
    words[base + 1] = dims[1];
    words[base + 2] = dims[2];
    words[base + 3] = layout.cell.to_bits();
    words[base + 4] = layout.low[0].to_bits();
    words[base + 5] = layout.low[1].to_bits();
    words[base + 6] = layout.low[2].to_bits();
    let mut next = table;
    for (cell, count) in counts.iter_mut().enumerate() {
        words[base + HEADER_WORDS + cell * 2] = next as u32;
        words[base + HEADER_WORDS + cell * 2 + 1] = *count;
        let start = next as u32;
        next += *count as usize;
        *count = start;
    }
    for (member, range) in layout.members.iter().zip(&layout.ranges) {
        for_each_cell(dims, range, |cell| {
            words[counts[cell] as usize] = *member;
            counts[cell] += 1;
        });
    }
}

/// Builds the indexes of a frame into `words`, for a buffer they start at
/// word zero of: the whole index, whose header names where the near index
/// starts, then the near index. Leaves nothing for layouts of no members.
/// `words` and `counts`, the room the build counts in, are kept between
/// builds, so a frame that builds its indexes anew allocates nothing.
pub fn build(layouts: &Layouts, words: &mut Vec<u32>, counts: &mut Vec<u32>) {
    words.clear();
    if layouts.whole.dims[0] == 0 {
        return;
    }
    append(&layouts.whole, words, counts);
    if layouts.near.dims[0] > 0 {
        words[NEAR_WORD] = words.len() as u32;
        append(&layouts.near, words, counts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The indexes of `layouts`, built into a buffer of their own.
    fn build(layouts: &Layouts) -> Vec<u32> {
        let mut words = Vec::new();
        super::build(layouts, &mut words, &mut Vec::new());
        words
    }
    /// The record of a grid of `cells` voxels a side at an origin.
    fn record(origin: [f32; 3], cells: u32) -> GridRecord {
        GridRecord {
            origin,
            voxel_word_offset: 0,
            dims: [cells; 3],
            palette_offset: 0,
            basis_x: [1.0, 0.0, 0.0],
            inverse_x: 1.0,
            basis_y: [0.0, 1.0, 0.0],
            inverse_y: 1.0,
            basis_z: [0.0, 0.0, 1.0],
            inverse_z: 1.0,
            dissolve: 0,
            padding: [0; 3],
        }
    }

    /// The grids the index at word `base` lists for a cell.
    fn listed(words: &[u32], base: usize, cell: usize) -> &[u32] {
        let start = words[base + HEADER_WORDS + cell * 2] as usize;
        let count = words[base + HEADER_WORDS + cell * 2 + 1] as usize;
        &words[start..start + count]
    }

    /// Every grid an index at word `base` lists in any cell, sorted.
    fn all_listed(words: &[u32], base: usize) -> Vec<u32> {
        let cells = (words[base] * words[base + 1] * words[base + 2]) as usize;
        let mut found: Vec<u32> = (0..cells)
            .flat_map(|cell| listed(words, base, cell).to_vec())
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    #[test]
    fn cells_list_the_grids_that_touch_them_in_member_order() {
        let records = [
            record([0.0, 0.0, 0.0], 64),
            record([20.0, 0.0, 0.0], 8),
            record([1.0, 1.0, 1.0], 8),
        ];
        let words = build(&layouts(&records, &[0, 1, 2], Some(Vec3::ZERO)));
        assert_eq!(&words[..3], &[7, 3, 3]);
        assert_eq!(words[NEAR_WORD], 0);
        assert_eq!(listed(&words, 0, 0), &[0, 2]);
        assert_eq!(listed(&words, 0, 6), &[1]);
        assert_eq!(listed(&words, 0, 3), &[] as &[u32]);
        let entries: u32 = (0..63).map(|cell| words[HEADER_WORDS + cell * 2 + 1]).sum();
        assert_eq!(words.len(), HEADER_WORDS + 63 * 2 + entries as usize);
    }

    #[test]
    fn a_grid_moving_inside_its_cells_keeps_the_layout() {
        let mut records = [record([0.0, 0.0, 0.0], 64), record([1.0, 1.0, 1.0], 8)];
        let before = layouts(&records, &[0, 1], None);
        records[1].origin = [1.4, 1.2, 0.9];
        assert_eq!(layouts(&records, &[0, 1], None), before);
        records[1].origin = [4.0, 1.2, 0.9];
        assert_ne!(layouts(&records, &[0, 1], None), before);
    }

    #[test]
    fn no_members_build_nothing() {
        assert!(build(&layouts(&[], &[], Some(Vec3::ZERO))).is_empty());
    }

    #[test]
    fn a_large_world_lists_what_is_near_the_camera_in_the_near_index_alone() {
        let records = [
            record([-900.0, 0.0, -900.0], 64),
            record([900.0, 0.0, 900.0], 64),
            record([2.0, 1.0, 2.0], 8),
            record([60.0, 1.0, 0.0], 64),
            record([300.0, 1.0, 0.0], 8),
        ];
        let layouts = layouts(&records, &[0, 1, 2, 3, 4], Some(Vec3::new(1.0, 2.0, 1.0)));
        let words = build(&layouts);
        let near = words[NEAR_WORD] as usize;
        assert!(near > 0);
        assert_eq!(&words[near..near + 3], &NEAR_CELLS);
        assert_eq!(all_listed(&words, near), vec![2, 3]);
        assert_eq!(all_listed(&words, 0), vec![0, 1, 3, 4]);
        let moved = super::layouts(&records, &[0, 1, 2, 3, 4], Some(Vec3::new(2.5, 2.0, 0.0)));
        assert_eq!(moved, layouts);
    }
}
