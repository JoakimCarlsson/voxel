//! Ray and shape casts against the solid cells of a voxel shape.

use crate::voxels::{OPEN_FACES, SOLID, VoxelCollision};
use voxel_math::{Basis, Vec3, select_min};

use crate::collision::ray_cast::{BoxHit as RayHit, Query as RayQuery};
use crate::collision::shape_cast::{self, BoxHit as CastHit};
use crate::collision::{BoxPose, Tolerances, box_aabb};

/// Translation components at or below this magnitude count as parallel to an
/// axis.
const PARALLEL_EPSILON: f32 = 1e-8;

/// Returns the pose of a cell of a voxel shape in world space.
fn cell_pose(pose: &BoxPose, voxels: &VoxelCollision, cell: [i32; 3]) -> BoxPose {
    let half = voxels.size() * 0.5;
    BoxPose {
        half_extents: Vec3::new(half, half, half),
        center: pose.center + pose.basis * voxels.cell_center(cell[0], cell[1], cell[2]),
        basis: pose.basis,
    }
}

/// Returns a component of a vector by axis index.
const fn component(v: Vec3, axis: usize) -> f32 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Casts a ray against the solid cells of a voxel shape with a cell walk. The
/// ray hits only when it enters a solid cell from outside within
/// `max_fraction`; a ray that starts inside a solid cell misses.
pub fn ray_voxels(
    query: &RayQuery,
    pose: &BoxPose,
    voxels: &VoxelCollision,
    max_fraction: f32,
) -> RayHit {
    let inverse = pose.basis.transposed();
    let half = voxels.half_extents();
    let scale = 1.0 / voxels.size();
    let origin = (inverse * (query.origin - pose.center) + half) * scale;
    let direction = (inverse * query.translation) * scale;
    let dims = voxels.dims();
    let extent = [dims[0] as f32, dims[1] as f32, dims[2] as f32];
    let mut enter = 0.0_f32;
    let mut leave = max_fraction;
    let mut face_axis = usize::MAX;
    let mut face_sign = 0.0_f32;
    for (axis, &length) in extent.iter().enumerate() {
        let o = component(origin, axis);
        let d = component(direction, axis);
        if d.abs() <= PARALLEL_EPSILON {
            if o < 0.0 || o > length {
                return RayHit::default();
            }
            continue;
        }
        let mut first = (0.0 - o) / d;
        let mut last = (length - o) / d;
        let mut sign = -1.0_f32;
        if first > last {
            std::mem::swap(&mut first, &mut last);
            sign = 1.0;
        }
        if first > enter {
            enter = first;
            face_axis = axis;
            face_sign = sign;
        }
        leave = select_min(leave, last);
        if enter > leave {
            return RayHit::default();
        }
    }
    let start = origin + direction * enter;
    let mut cell = [0_i32; 3];
    let mut step = [0_i32; 3];
    let mut next = [f32::MAX; 3];
    let mut delta = [f32::MAX; 3];
    for axis in 0..3 {
        let s = component(start, axis);
        let d = component(direction, axis);
        cell[axis] = (s.floor() as i32).clamp(0, dims[axis] as i32 - 1);
        if d > PARALLEL_EPSILON {
            step[axis] = 1;
            delta[axis] = 1.0 / d;
            next[axis] = enter + ((cell[axis] + 1) as f32 - s) * delta[axis];
        } else if d < -PARALLEL_EPSILON {
            step[axis] = -1;
            delta[axis] = -1.0 / d;
            next[axis] = enter + (s - cell[axis] as f32) * delta[axis];
        }
    }
    let mut at = enter;
    let mut normal_axis = face_axis;
    let mut normal_sign = face_sign;
    loop {
        if voxels.flags_at(cell[0], cell[1], cell[2]) & SOLID != 0 {
            if normal_axis == usize::MAX {
                return RayHit::default();
            }
            let mut local = Vec3::ZERO;
            match normal_axis {
                0 => local.x = normal_sign,
                1 => local.y = normal_sign,
                _ => local.z = normal_sign,
            }
            return RayHit {
                position: query.origin + query.translation * at,
                normal: pose.basis * local,
                fraction: at,
                hit: at > 0.0,
            };
        }
        let mut axis = 0;
        if next[1] < next[axis] {
            axis = 1;
        }
        if next[2] < next[axis] {
            axis = 2;
        }
        if next[axis] > leave || step[axis] == 0 {
            return RayHit::default();
        }
        at = next[axis];
        cell[axis] += step[axis];
        if cell[axis] < 0 || cell[axis] >= dims[axis] as i32 {
            return RayHit::default();
        }
        next[axis] += delta[axis];
        normal_axis = axis;
        normal_sign = -(step[axis] as f32);
    }
}

/// Returns whether the face of a cell that a normal points out of is open.
fn leaves_through_open_face(normal: Vec3, basis: &Basis, flags: u8) -> bool {
    let local = basis.transposed() * normal;
    let (axis, value) =
        [(0, local.x), (1, local.y), (2, local.z)]
            .into_iter()
            .fold((0, 0.0_f32), |best, item| {
                if item.1.abs() > best.1.abs() {
                    item
                } else {
                    best
                }
            });
    let bit = axis * 2 + usize::from(value > 0.0);
    flags & (1 << bit) != 0
}

/// Sweeps a box along a translation against the solid cells of a voxel shape
/// and returns the earliest contact through an open face, or no hit.
pub fn cast_voxels(
    moving: &BoxPose,
    translation: Vec3,
    pose: &BoxPose,
    voxels: &VoxelCollision,
    tolerances: &Tolerances,
    max_fraction: f32,
) -> CastHit {
    let to_local = pose.basis.transposed();
    let local = |at: Vec3| BoxPose {
        half_extents: moving.half_extents,
        center: to_local * (at - pose.center),
        basis: to_local * moving.basis,
    };
    let bounds =
        box_aabb(&local(moving.center)).merge(&box_aabb(&local(moving.center + translation)));
    let reach = tolerances.speculative_distance;
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5 + Vec3::new(reach, reach, reach);
    let low = voxels.cell_of(center - radius);
    let high = voxels.cell_of(center + radius);
    let dims = voxels.dims();
    let mut best = CastHit::default();
    let mut earliest = max_fraction;
    for z in low[2].max(0)..=high[2].min(dims[2] as i32 - 1) {
        for y in low[1].max(0)..=high[1].min(dims[1] as i32 - 1) {
            for x in low[0].max(0)..=high[0].min(dims[0] as i32 - 1) {
                let flags = voxels.flags_at(x, y, z);
                if flags & SOLID == 0 || flags & OPEN_FACES == 0 {
                    continue;
                }
                let target = cell_pose(pose, voxels, [x, y, z]);
                let cast =
                    shape_cast::against_box(moving, translation, &target, tolerances, earliest);
                if cast.hit
                    && cast.fraction < earliest
                    && leaves_through_open_face(cast.normal, &pose.basis, flags)
                {
                    earliest = cast.fraction;
                    best = cast;
                }
            }
        }
    }
    best
}
