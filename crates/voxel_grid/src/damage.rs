//! Stress that impacts leave in the cells of a grid.

use voxel_math::{Transform, Vec3, select_max};

use crate::grid::{Coord, Grid, VOXEL_SIZE_METERS};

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

/// The stress accumulated in every cell of one grid during a step.
#[derive(Clone, Debug)]
pub struct Damage {
    /// One stress value per cell, in grid order.
    stress: Vec<f32>,
    /// The corners of the box around every cell that took stress, once one
    /// did.
    touched: Option<(Coord, Coord)>,
}

impl Damage {
    /// Creates an empty field for a grid.
    pub fn new(grid: &Grid) -> Self {
        Self {
            stress: vec![0.0; grid.cells().len()],
            touched: None,
        }
    }

    /// The stress of every cell, in grid order.
    pub fn stress(&self) -> &[f32] {
        &self.stress
    }

    /// The lowest and highest corner of the box around every cell that took
    /// stress; `None` while none has.
    pub const fn touched(&self) -> Option<(Coord, Coord)> {
        self.touched
    }

    /// Widens the touched box to hold a cell.
    fn touch(&mut self, coord: Coord) {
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
    }

    /// Adds the stress of one impact to the solid cells near it.
    ///
    /// `body` is the pose of the body that owns the grid and `point` the impact
    /// in world space.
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
        let low = |center: f32| ((center - radius) / size).floor() as i32;
        let high = |center: f32, extent: u32| {
            (((center + radius) / size).floor() as i32).min(extent as i32 - 1)
        };
        let (min_x, min_y, min_z) = (
            low(local.x).max(0),
            low(local.y).max(0),
            low(local.z).max(0),
        );
        let (max_x, max_y, max_z) = (
            high(local.x, dims.x),
            high(local.y, dims.y),
            high(local.z, dims.z),
        );
        let force = impulse / params.fixed_step_seconds;
        let base_stress = force / (size * size);
        let falloff = select_max(params.falloff_radius, size * 0.5);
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
                    let distance = (center - local).length();
                    if distance <= radius {
                        let ratio = distance / falloff;
                        if let Some(stress) = self.stress.get_mut(index) {
                            *stress += base_stress / (1.0 + ratio * ratio);
                            self.touch(coord);
                        }
                    }
                }
            }
        }
    }
}
