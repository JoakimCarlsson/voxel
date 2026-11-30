//! What a step does to the cells of a grid before any of them is taken out:
//! the stress impacts leave, and the cells holes carve.
//!
//! Both break a ragged ball out of the grid rather than a smooth one: the
//! distance of a cell from the middle is warped by a fixed wobble of its
//! direction and its place, so an edge looks rough and is the same every
//! time. The cells within [`RIM_METERS`] of the edge are pulverised, and only
//! what lies deeper comes away as debris.

use std::collections::HashMap;

use voxel_math::{Transform, Vec3, select_max};

use crate::bands::{material_hardness, material_type};
use crate::grid::{Coord, Grid, VOXEL_SIZE_METERS};

/// Metres from the edge of what breaks within which a cell is pulverised
/// instead of coming away as debris.
pub const RIM_METERS: f32 = 0.185;

/// The widest a hole may be, in metres from its middle.
pub const MAXIMUM_HOLE_RADIUS: f32 = 5.0;

/// The most the wobble stretches a distance by, as a share of it.
const WOBBLE: f32 = 0.2 / 0.75;

/// How an impact spreads over a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct ImpactParams {
    /// The distance from the impact beyond which a cell takes no stress.
    pub radius: f32,
    /// The distance over which stress falls to a quarter.
    pub falloff_radius: f32,
    /// The length of the physics step the impulse was applied over.
    pub fixed_step_seconds: f32,
}

/// A hole to carve out of the grids it reaches: a ragged ball that removes
/// soft materials throughout, harder ones only nearer its middle and the
/// hardest nowhere. [`crate::material_hardness`] gives the class of a
/// material.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Hole {
    /// The middle of the hole in world space.
    pub point: Vec3,
    /// Metres from the middle within which materials of class 0 are removed;
    /// at most [`MAXIMUM_HOLE_RADIUS`].
    pub soft_radius: f32,
    /// Metres within which materials of class 1 are removed as well; at most
    /// the soft radius.
    pub medium_radius: f32,
    /// Metres within which materials of class 2 are removed as well; at most
    /// the medium radius.
    pub hard_radius: f32,
}

impl Hole {
    /// The radii brought into order: none negative, the soft one at most
    /// [`MAXIMUM_HOLE_RADIUS`], and each harder one at most the one before.
    fn radii(&self) -> [f32; 3] {
        let soft = self.soft_radius.clamp(0.0, MAXIMUM_HOLE_RADIUS);
        let medium = self.medium_radius.clamp(0.0, soft);
        let hard = self.hard_radius.clamp(0.0, medium);
        [soft, medium, hard]
    }
}

/// What a hole did to a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Carved {
    /// No hole removed the cell.
    No,
    /// A hole removed the cell and pulverised it.
    Dust,
    /// A hole removed the cell, which comes away as debris.
    Debris,
}

/// What a step did to one cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mark {
    /// The stress the impacts left in the cell.
    pub(crate) stress: f32,
    /// The stress the impacts would have left had each been
    /// [`RIM_METERS`] further away: a cell that fails under it lies deeper
    /// than the rim.
    pub(crate) core: f32,
    /// What the holes did to the cell.
    pub(crate) carved: Carved,
}

/// The stress and the holes of one grid during a step.
///
/// A mark is kept for the cells an impact or a hole reached and for no
/// others, so a field costs those cells, however large the grid is and
/// however far apart the impacts land.
#[derive(Clone, Debug)]
pub struct Damage {
    /// The mark of each cell that has one, by the key of the cell.
    marks: HashMap<u32, Mark>,
    /// The corners of the box around every marked cell, once there is one.
    touched: Option<(Coord, Coord)>,
}

/// The key of a cell: its coordinates packed so that keys are in grid order,
/// x fastest, then y, then z. An axis of a grid has at most 512 cells.
const fn key(coord: Coord) -> u32 {
    (coord.z << 20) | (coord.y << 10) | coord.x
}

/// The cell of a key.
const fn cell(key: u32) -> Coord {
    Coord {
        x: key & 1023,
        y: (key >> 10) & 1023,
        z: key >> 20,
    }
}

/// The distance of a cell from the middle of what breaks, warped so that the
/// edge is ragged. `offset` is the way from the middle to the cell in cells.
///
/// The direction of the cell stretches or shrinks the distance by up to
/// [`WOBBLE`] in broad lobes, and the place of the cell moves it by a few
/// centimetres from one cell to the next. Neither is random, so the same hit
/// leaves the same edge.
pub(crate) fn ragged_distance(offset: Vec3) -> f32 {
    let length = offset.length();
    if length <= 0.0 {
        return 0.0;
    }
    let toward = offset / length;
    let broad = (toward.x * 3.0).sin() * (toward.y * 4.0).cos() * (toward.z * 2.5).sin();
    let fine = (toward.x * 9.0).sin() * (toward.y * 4.0).cos() * (toward.z * 7.0).sin();
    let scale = 1.0 + (0.1 * broad + 0.1 * fine.signum() * fine.abs().sqrt()) / 0.75;
    let grain = (offset.x * 0.65 + offset.y * 0.81 + offset.z * 1.49).sin();
    let inset = (grain * 0.49 + 0.5).sqrt() * 0.05;
    select_max(length * VOXEL_SIZE_METERS + 0.035 - inset, 0.0) / scale
}

/// The first and last cell along one axis of a ball of `reach` metres about
/// `center`, in a grid of `extent` cells along that axis; the first is above
/// the last when the ball misses the grid.
fn span(center: f32, reach: f32, extent: u32) -> (i32, i32) {
    let size = VOXEL_SIZE_METERS;
    let low = ((center - reach) / size).floor() as i32;
    let high = ((center + reach) / size).floor() as i32;
    (low.max(0), high.min(extent as i32 - 1))
}

impl Damage {
    /// Creates an empty field for a grid.
    pub fn new(_grid: &Grid) -> Self {
        Self {
            marks: HashMap::new(),
            touched: None,
        }
    }

    /// The stress of a cell; zero for a cell no impact reached.
    pub fn stress_at(&self, coord: Coord) -> f32 {
        self.marks.get(&key(coord)).map_or(0.0, |mark| mark.stress)
    }

    /// Every marked cell with its mark, in grid order: x fastest, then y,
    /// then z.
    pub(crate) fn marked(&self) -> Vec<(Coord, Mark)> {
        let mut cells: Vec<(u32, Mark)> =
            self.marks.iter().map(|(&key, &mark)| (key, mark)).collect();
        cells.sort_unstable_by_key(|&(key, _)| key);
        cells
            .into_iter()
            .map(|(key, mark)| (cell(key), mark))
            .collect()
    }

    /// The lowest and highest corner of the box around every cell an impact
    /// or a hole reached; `None` while there is none.
    pub const fn touched(&self) -> Option<(Coord, Coord)> {
        self.touched
    }

    /// The mark of a cell, made when the cell has none yet.
    fn mark(&mut self, coord: Coord) -> &mut Mark {
        let (low, high) = self.touched.unwrap_or((coord, coord));
        self.touched = Some((
            Coord {
                x: low.x.min(coord.x),
                y: low.y.min(coord.y),
                z: low.z.min(coord.z),
            },
            Coord {
                x: high.x.max(coord.x),
                y: high.y.max(coord.y),
                z: high.z.max(coord.z),
            },
        ));
        self.marks.entry(key(coord)).or_insert(Mark {
            stress: 0.0,
            core: 0.0,
            carved: Carved::No,
        })
    }

    /// Adds the stress of one impact to the solid cells near it.
    ///
    /// `body` is the pose of the body that owns the grid and `point` the impact
    /// in world space. The distance of a cell is its ragged distance, so what
    /// fails is a rough ball.
    pub fn add_impact(
        &mut self,
        grid: &Grid,
        body: &Transform,
        point: Vec3,
        impulse: f32,
        params: &ImpactParams,
    ) {
        let local = body.basis.transposed().apply(point - body.origin);
        let size = VOXEL_SIZE_METERS;
        let radius = params.radius;
        let dims = grid.dims();
        let reach = radius * (1.0 + WOBBLE) + size;
        let (min_x, max_x) = span(local.x, reach, dims.x);
        let (min_y, max_y) = span(local.y, reach, dims.y);
        let (min_z, max_z) = span(local.z, reach, dims.z);
        let force = impulse / params.fixed_step_seconds;
        let base_stress = force / (size * size);
        let falloff = select_max(params.falloff_radius, size * 0.5);
        let stress_at = |distance: f32| {
            if distance > radius {
                return 0.0;
            }
            let ratio = distance / falloff;
            base_stress / (1.0 + ratio * ratio)
        };

        for z in min_z..=max_z {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let coord = Coord {
                        x: x as u32,
                        y: y as u32,
                        z: z as u32,
                    };
                    let index = grid.index_of(coord);
                    if grid.cells().get(index).copied().unwrap_or(0) == 0 {
                        continue;
                    }
                    let center = Vec3::new(
                        (x as f32 + 0.5) * size,
                        (y as f32 + 0.5) * size,
                        (z as f32 + 0.5) * size,
                    );
                    let distance = ragged_distance((center - local) / size);
                    if distance <= radius {
                        let mark = self.mark(coord);
                        mark.stress += stress_at(distance);
                        mark.core += stress_at(distance + RIM_METERS);
                    }
                }
            }
        }
    }

    /// Carves one hole out of the solid cells it reaches.
    ///
    /// `body` is the pose of the body that owns the grid. A cell is removed
    /// when its ragged distance from the middle of the hole is within the
    /// radius of its material's class and its material has a finite strength.
    /// A removed cell within [`RIM_METERS`] of the edge of any of the three
    /// radii is pulverised and the rest come away as debris. A cell an
    /// earlier hole of the step removed is left as that hole had it.
    pub fn add_hole(&mut self, grid: &Grid, body: &Transform, hole: &Hole) {
        let [soft, medium, hard] = hole.radii();
        if soft <= 0.0 {
            return;
        }
        let local = body.basis.transposed().apply(hole.point - body.origin);
        let size = VOXEL_SIZE_METERS;
        let dims = grid.dims();
        let reach = soft * (1.0 + WOBBLE) + size;
        let (min_x, max_x) = span(local.x, reach, dims.x);
        let (min_y, max_y) = span(local.y, reach, dims.y);
        let (min_z, max_z) = span(local.z, reach, dims.z);
        let in_rim =
            |distance: f32, radius: f32| distance < radius && distance > radius - RIM_METERS;

        for z in min_z..=max_z {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let coord = Coord {
                        x: x as u32,
                        y: y as u32,
                        z: z as u32,
                    };
                    let material = grid.cells().get(grid.index_of(coord)).copied().unwrap_or(0);
                    if material == 0 {
                        continue;
                    }
                    let center = Vec3::new(
                        (x as f32 + 0.5) * size,
                        (y as f32 + 0.5) * size,
                        (z as f32 + 0.5) * size,
                    );
                    let distance = ragged_distance((center - local) / size);
                    if distance >= soft {
                        continue;
                    }
                    let tier = if distance < hard {
                        2
                    } else {
                        u8::from(distance < medium)
                    };
                    let breakable = grid
                        .palette()
                        .get(usize::from(material))
                        .is_some_and(|entry| entry.strength.is_finite());
                    if !breakable || material_hardness(material_type(material)) > tier {
                        continue;
                    }
                    let dust = in_rim(distance, soft)
                        || in_rim(distance, medium)
                        || in_rim(distance, hard);
                    let mark = self.mark(coord);
                    if mark.carved == Carved::No {
                        mark.carved = if dust { Carved::Dust } else { Carved::Debris };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{MaterialType, default_material, material_band_first};
    use crate::grid::{CellBox, Dims};

    /// A block of 40 cells a side whose lower half along x is plaster, then a
    /// quarter of brick and a quarter of rock.
    fn layered() -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let side = 40;
        let Ok(mut grid) = Grid::new(
            Dims {
                x: side,
                y: side,
                z: side,
            },
            Vec3::ZERO,
            &palette,
        ) else {
            panic!("the grid should be valid");
        };
        let slab = |first: u32, last: u32| CellBox {
            min: Coord {
                x: first,
                y: 0,
                z: 0,
            },
            max: Coord {
                x: last,
                y: side - 1,
                z: side - 1,
            },
        };
        let plaster = material_band_first(MaterialType::Plaster);
        let brick = material_band_first(MaterialType::Brick);
        let rock = material_band_first(MaterialType::Rock);
        assert!(grid.fill(slab(0, 19), plaster).is_ok());
        assert!(grid.fill(slab(20, 29), brick).is_ok());
        assert!(grid.fill(slab(30, 39), rock).is_ok());
        grid
    }

    /// The ragged distance stays within the wobble of the true one.
    #[test]
    fn the_ragged_distance_follows_the_true_one() {
        for index in 0..500_u32 {
            let turn = index as f32 * 2.399_963;
            let height = 1.0 - 2.0 * (index as f32 + 0.5) / 500.0;
            let ring = (1.0 - height * height).sqrt();
            let offset = Vec3::new(ring * turn.cos(), height, ring * turn.sin()) * 20.0;
            let ragged = ragged_distance(offset);
            assert!(ragged > 2.0 / (1.0 + WOBBLE) - 0.06, "{ragged}");
            assert!(ragged < 2.0 / (1.0 - WOBBLE) + 0.06, "{ragged}");
        }
        assert!(ragged_distance(Vec3::ZERO).abs() < 1e-6);
    }

    /// A hole takes soft material further out than hard material and never
    /// rock, and pulverises the cells at its edge.
    #[test]
    fn a_hole_removes_by_hardness() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_hole(
            &grid,
            &Transform::IDENTITY,
            &Hole {
                point: Vec3::new(2.0, 2.0, 2.0),
                soft_radius: 1.5,
                medium_radius: 0.6,
                hard_radius: 0.0,
            },
        );
        let marked = damage.marked();
        assert!(!marked.is_empty());
        let (mut plaster, mut brick, mut dust, mut debris) = (0, 0, 0, 0);
        for (coord, mark) in &marked {
            assert_ne!(mark.carved, Carved::No);
            assert!(coord.x < 30, "rock never goes");
            if coord.x < 20 {
                plaster += 1;
            } else {
                brick += 1;
                assert!(coord.x < 28, "brick goes only near the middle");
            }
            if mark.carved == Carved::Dust {
                dust += 1;
            } else {
                debris += 1;
            }
        }
        assert!(plaster > 4 * brick);
        assert!(brick > 0);
        assert!(dust > 0);
        assert!(debris > dust);
    }

    /// A hole narrower than the rim leaves nothing but dust.
    #[test]
    fn a_small_hole_is_all_dust() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_hole(
            &grid,
            &Transform::IDENTITY,
            &Hole {
                point: Vec3::new(1.0, 2.0, 2.0),
                soft_radius: 0.18,
                medium_radius: 0.0,
                hard_radius: 0.0,
            },
        );
        let marked = damage.marked();
        assert!(!marked.is_empty());
        assert!(marked.iter().all(|(_, mark)| mark.carved == Carved::Dust));
    }

    /// The radii of a hole are brought into order.
    #[test]
    fn radii_are_ordered() {
        let hole = Hole {
            point: Vec3::ZERO,
            soft_radius: 9.0,
            medium_radius: 7.0,
            hard_radius: -1.0,
        };
        assert_eq!(
            hole.radii(),
            [MAXIMUM_HOLE_RADIUS, MAXIMUM_HOLE_RADIUS, 0.0]
        );
    }
}
