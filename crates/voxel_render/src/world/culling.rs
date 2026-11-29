//! Which grids the primary pass draws, and in what order.
//!
//! A grid whose box lies outside the view is not drawn at all; it stays in the
//! grid table and the world volume, so it still casts shadows into the view.
//! A grid faded out entirely is not drawn either, so it costs the pass nothing.
//! Grids far from the camera are drawn first, nearest first, as the front faces
//! of their boxes, so the depth test can reject a box behind what is already
//! drawn before its fragment traces anything. Grids near the camera, whose
//! front faces the near plane would clip, follow as back faces.

use voxel_math::{Vec3, select_max};

use crate::frame::{Camera, Mat4, VOXEL_SIZE_METERS};
use crate::grid_table::{GridRecord, world_bounds};

/// How many near plane distances around the camera a grid counts as near it.
const NEAR_MARGIN_SCALE: f32 = 2.0;

/// Metres added to that distance.
const NEAR_MARGIN_METERS: f32 = 0.25;

/// Relative slack of a clip plane test, against rounding.
const CLIP_MARGIN: f32 = 1e-4;

/// The grids to draw, far ones first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visible {
    /// Grid table indices: the far grids nearest first, then the near grids.
    pub order: Vec<u32>,
    /// How many of the grids are far.
    pub far: u32,
}

impl Visible {
    /// How many grids are near the camera.
    pub fn near(&self) -> u32 {
        self.order.len() as u32 - self.far
    }
}

/// Whether a grid's box may touch the view of `view_projection`, a matrix in
/// the Vulkan convention: false when all eight corners lie outside one
/// clip plane.
pub fn intersects_view(record: &GridRecord, view_projection: &Mat4) -> bool {
    let size = Vec3::new(
        record.dims[0] as f32 * VOXEL_SIZE_METERS,
        record.dims[1] as f32 * VOXEL_SIZE_METERS,
        record.dims[2] as f32 * VOXEL_SIZE_METERS,
    );
    let origin = Vec3::from_array(record.origin);
    let basis_x = Vec3::from_array(record.basis_x);
    let basis_y = Vec3::from_array(record.basis_y);
    let basis_z = Vec3::from_array(record.basis_z);
    let mut outside_all = 0x3f_u32;
    for corner in 0..8u32 {
        let local = Vec3::new(
            if corner & 1 != 0 { size.x } else { 0.0 },
            if corner & 2 != 0 { size.y } else { 0.0 },
            if corner & 4 != 0 { size.z } else { 0.0 },
        );
        let world = origin + basis_x * local.x + basis_y * local.y + basis_z * local.z;
        let [x, y, z, w] = view_projection.transform_point4(world);
        let margin = CLIP_MARGIN * select_max(1.0, w.abs());
        let outside = u32::from(x < -w - margin)
            | u32::from(x > w + margin) << 1
            | u32::from(y < -w - margin) << 2
            | u32::from(y > w + margin) << 3
            | u32::from(z < -margin) << 4
            | u32::from(z > w + margin) << 5;
        outside_all &= outside;
        if outside_all == 0 {
            return true;
        }
    }
    false
}

/// Whether the camera is within the near margin of a grid's bounds.
fn near_camera(record: &GridRecord, camera: &Camera) -> bool {
    let (low, high) = world_bounds(record);
    let margin = camera.z_near * NEAR_MARGIN_SCALE + NEAR_MARGIN_METERS;
    let position = camera.position;
    position.x >= low.x - margin
        && position.x <= high.x + margin
        && position.y >= low.y - margin
        && position.y <= high.y + margin
        && position.z >= low.z - margin
        && position.z <= high.z + margin
}

/// The grids of `records` to draw for `camera`; every grid, as back faces,
/// without one. A grid whose fade leaves it no pixel is never drawn.
pub fn visible_grids(records: &[GridRecord], camera: Option<&Camera>) -> Visible {
    let Some(camera) = camera else {
        return Visible {
            order: (0..records.len() as u32)
                .filter(|&index| records[index as usize].is_drawn())
                .collect(),
            far: 0,
        };
    };
    let mut far: Vec<(u32, f32)> = Vec::new();
    let mut near: Vec<u32> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        if !record.is_drawn() || !intersects_view(record, &camera.view_projection) {
            continue;
        }
        if near_camera(record, camera) || camera.orthographic {
            near.push(index as u32);
            continue;
        }
        let (low, high) = world_bounds(record);
        let offset = (low + high) * 0.5 - camera.position;
        far.push((index as u32, offset.dot(offset)));
    }
    far.sort_by(|a, b| a.1.total_cmp(&b.1));
    let far_count = far.len() as u32;
    let order = far
        .into_iter()
        .map(|(index, _)| index)
        .chain(near)
        .collect();
    Visible {
        order,
        far: far_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::GridFade;
    use crate::grid_table::dissolve_of;

    /// A record of eight voxels a side at the origin with a fade.
    fn record(fade: GridFade) -> GridRecord {
        GridRecord {
            dims: [8; 3],
            basis_x: [1.0, 0.0, 0.0],
            inverse_x: 1.0,
            basis_y: [0.0, 1.0, 0.0],
            inverse_y: 1.0,
            basis_z: [0.0, 0.0, 1.0],
            inverse_z: 1.0,
            dissolve: dissolve_of(fade),
            ..GridRecord::default()
        }
    }

    #[test]
    fn a_grid_faded_out_is_not_drawn() {
        let records = [
            record(GridFade::OPAQUE),
            record(GridFade::new(0.0, false)),
            record(GridFade::new(0.25, true)),
            record(GridFade::new(0.0, true)),
        ];
        assert_eq!(visible_grids(&records, None).order, vec![0, 2]);
    }
}
