//! Voxel narrowphase: the solid cells of a voxel shape against a box or
//! against another voxel shape, grouped into manifolds by contact normal.
//!
//! Only cells with an open face are visited, so the interior of a body costs
//! nothing. Each pair of cells is tested as two cubes with the box
//! narrowphase, and a contact whose normal points through a face that touches
//! another solid cell is discarded or bent along the faces that are open, so
//! a body does not catch on the seams between cells of a flat surface.

use crate::material::Material;
use crate::parallel::blocks;
use crate::voxels::{OPEN_FACES, SOLID, VoxelCollision};
use std::ops::Range;
use std::sync::{Mutex, PoisonError};
use voxel_math::{Aabb, Basis, Vec3, ceil_to_i32, floor_to_i32};
use voxel_tasks::Pool;

use crate::collision::narrow_phase::{
    Candidate, SeparationCache, perpendicular, reduce_candidates, warm_start,
};
use crate::collision::{
    BoxPose, Manifold, Tolerances, box_aabb, boxes_parted_beyond, collide_boxes, manifold,
};

/// Most manifolds, each with its own normal, that one pair of shapes keeps.
pub const MAX_CLUSTERS: usize = 4;

/// Two contact normals whose dot product exceeds this belong to one manifold.
const CLUSTER_DOT: f32 = 0.95;

/// Previous and new manifolds whose normals agree by more than this carry
/// accumulated impulses from one to the other.
pub const CONTINUITY_DOT: f32 = 0.9;

/// Shortest the normal may remain after the faces that touch solid cells have
/// been taken out of it; a contact that loses more is discarded.
const MIN_RETAINED_NORMAL: f32 = 0.9;

/// Fraction of a cell two cells must overlap by for the faces that touch other
/// solid cells to stop mattering: bodies that sank into each other have to be
/// pushed apart along whatever axis is shallowest.
const DEEP_OVERLAP_FRACTION: f32 = 0.5;

/// The square root of three, the reach of a cube's corner from its centre in
/// units of its half size.
const SQRT_3: f32 = 1.732_050_8;

/// Most contact points of one manifold kept as they are found. A manifold
/// that finds more keeps only the outermost of them from then on.
const MAX_CLUSTER_CANDIDATES: usize = 64;

/// Number of directions in the plane of a manifold along which the outermost
/// point is kept.
const EXTREME_DIRECTIONS: usize = 8;

/// What a voxel shape collides against.
#[derive(Clone, Copy, Debug)]
pub enum Collider<'a> {
    /// A box with a physics material.
    Box(&'a BoxPose, &'a Material),
    /// A voxel grid placed by the pose of its bounding box.
    Voxels(&'a BoxPose, &'a VoxelCollision),
}

impl Collider<'_> {
    /// Returns the pose of the box that bounds the collider.
    const fn pose(&self) -> &BoxPose {
        match self {
            Self::Box(pose, _) | Self::Voxels(pose, _) => pose,
        }
    }
}

/// The manifolds one pair of shapes produced, each with the materials of the
/// cells at its deepest point.
#[derive(Clone, Copy, Debug)]
pub struct Clusters {
    /// The manifolds, deepest first; the first `count` are live.
    pub manifolds: [Manifold; MAX_CLUSTERS],
    /// Materials of the two shapes at the deepest point of each manifold.
    pub materials: [(Material, Material); MAX_CLUSTERS],
    /// Number of live manifolds.
    pub count: usize,
}

impl Default for Clusters {
    /// Returns no manifolds.
    fn default() -> Self {
        Self {
            manifolds: [Manifold::default(); MAX_CLUSTERS],
            materials: [(Material::default(), Material::default()); MAX_CLUSTERS],
            count: 0,
        }
    }
}

/// A contact point found by testing two cells, in the frame of the grid of the
/// first shape.
#[derive(Clone, Copy, Debug)]
struct FoundPoint<'a> {
    /// The point, its separation and its feature id.
    candidate: Candidate,
    /// Normal from the first shape to the second.
    normal: Vec3,
    /// Materials of the two cells.
    materials: (&'a Material, &'a Material),
}

/// The outermost contact points of a manifold that found more points than it
/// keeps: the farthest along eight directions in its plane, and the deepest.
/// A patch of thousands of cells is then followed in constant space, a point
/// at a time, and the points that bound it are what is left.
#[derive(Clone, Copy, Debug)]
struct Extremes {
    /// First axis of the plane.
    u: Vec3,
    /// Second axis of the plane.
    v: Vec3,
    /// How far the point kept for each direction lies along it.
    scores: [f32; EXTREME_DIRECTIONS],
    /// The point kept for each direction.
    points: [Candidate; EXTREME_DIRECTIONS],
    /// The deepest point.
    deepest: Candidate,
}

impl Extremes {
    /// Starts with no points, in the plane of a normal.
    fn new(normal: Vec3) -> Self {
        let u = perpendicular(normal);
        Self {
            u,
            v: normal.cross(u),
            scores: [-f32::MAX; EXTREME_DIRECTIONS],
            points: [Candidate::default(); EXTREME_DIRECTIONS],
            deepest: Candidate {
                separation: f32::MAX,
                ..Candidate::default()
            },
        }
    }

    /// Takes a point in, in place of each kept point it lies beyond. The
    /// earlier of two points equally far along a direction stays.
    fn add(&mut self, candidate: &Candidate) {
        let along_u = self.u.dot(candidate.point);
        let along_v = self.v.dot(candidate.point);
        let scores = [
            along_u,
            -along_u,
            along_v,
            -along_v,
            along_u + along_v,
            along_v - along_u,
            -along_u - along_v,
            along_u - along_v,
        ];
        for (direction, score) in scores.into_iter().enumerate() {
            if score > self.scores[direction] {
                self.scores[direction] = score;
                self.points[direction] = *candidate;
            }
        }
        if candidate.separation < self.deepest.separation {
            self.deepest = *candidate;
        }
    }

    /// Writes the kept points to `points`, each once, the deepest last.
    fn collect(&self, points: &mut Vec<Candidate>) {
        points.clear();
        for (direction, candidate) in self.points.iter().enumerate() {
            if self.scores[direction] > -f32::MAX
                && !points
                    .iter()
                    .any(|kept| kept.feature_id == candidate.feature_id)
            {
                points.push(*candidate);
            }
        }
        if self.deepest.separation < f32::MAX
            && !points
                .iter()
                .any(|kept| kept.feature_id == self.deepest.feature_id)
        {
            points.push(self.deepest);
        }
    }
}

/// Contact points that share a normal.
#[derive(Debug)]
struct Cluster {
    /// Normal of the deepest point.
    normal: Vec3,
    /// Depth of the deepest point, its separation.
    deepest: f32,
    /// Materials at the deepest point.
    materials: (Material, Material),
    /// The points, while there are at most [`MAX_CLUSTER_CANDIDATES`].
    points: Vec<Candidate>,
    /// The outermost points, once there were more.
    extremes: Option<Extremes>,
}

/// Returns the pose of `b` in the frame of `a`.
fn relative_pose(a: &BoxPose, b: &BoxPose) -> BoxPose {
    let to_local = a.basis.transposed();
    BoxPose {
        half_extents: b.half_extents,
        center: to_local * (b.center - a.center),
        basis: to_local * b.basis,
    }
}

/// Prepares the separating axes of a cell of `first` and a cell of `second`,
/// whose axes are `basis` in the frame of the first grid. Every pair of cells
/// of the two grids shares them.
fn cell_separation_cache(
    first: &VoxelCollision,
    second: &VoxelCollision,
    basis: &Basis,
) -> SeparationCache {
    let half_a = first.size() * 0.5;
    let half_b = second.size() * 0.5;
    SeparationCache::new(
        &BoxPose {
            half_extents: Vec3::new(half_a, half_a, half_a),
            basis: Basis::IDENTITY,
            ..BoxPose::default()
        },
        &BoxPose {
            half_extents: Vec3::new(half_b, half_b, half_b),
            basis: *basis,
            ..BoxPose::default()
        },
    )
}

/// Returns a mixed hash of a pair of cells and a box feature.
fn feature_hash(cell_a: u32, cell_b: u32, feature: u32) -> u32 {
    let mut hash = cell_a.wrapping_mul(0x9E37_79B1);
    hash ^= cell_b.wrapping_mul(0x85EB_CA77).rotate_left(13);
    hash ^= feature.wrapping_mul(0xC2B2_AE3D).rotate_left(7);
    hash ^ (hash >> 15)
}

/// Returns the index of a cell for hashing.
const fn cell_index(dims: [u32; 3], x: i32, y: i32, z: i32) -> u32 {
    x as u32 + dims[0] * (y as u32 + dims[1] * z as u32)
}

/// Removes from `normal`, given in the axes of a cell, the components that
/// point through a face that touches another solid cell.
fn open_faces_only(normal: Vec3, flags: u8) -> Vec3 {
    let open = |negative: u8, positive: u8, component: f32| {
        let bit = if component > 0.0 { positive } else { negative };
        if flags & (1 << bit) != 0 {
            component
        } else {
            0.0
        }
    };
    Vec3::new(
        open(0, 1, normal.x),
        open(2, 3, normal.y),
        open(4, 5, normal.z),
    )
}

/// Takes the closed faces out of a contact normal of two cells, `normal` in
/// the frame of the first grid pointing from the first cell to the second, and
/// returns the bent unit normal, or nothing when the contact is not through
/// open faces. `basis_b` carries the axes of the second cell, absent for a
/// plain box.
fn open_normal(normal: Vec3, flags_a: u8, second: Option<(&Basis, u8)>) -> Option<Vec3> {
    let mut bent = open_faces_only(normal, flags_a);
    if bent.length() < MIN_RETAINED_NORMAL {
        return None;
    }
    bent = bent.normalize();
    if let Some((basis, flags_b)) = second {
        let in_b = basis.transposed() * -bent;
        let masked = open_faces_only(in_b, flags_b);
        if masked.length() < MIN_RETAINED_NORMAL {
            return None;
        }
        bent = -(*basis * masked.normalize());
    }
    Some(bent)
}

/// Visits the cells of a grid whose centres may lie within `reach` of a box
/// `center` of radius `radius` on each axis, as an inclusive cell range.
fn cell_range(
    voxels: &VoxelCollision,
    center: Vec3,
    radius: Vec3,
    reach: f32,
) -> Option<([i32; 3], [i32; 3])> {
    let low = voxels.cell_of(center - radius - Vec3::new(reach, reach, reach));
    let high = voxels.cell_of(center + radius + Vec3::new(reach, reach, reach));
    let dims = voxels.dims();
    let first = [low[0].max(0), low[1].max(0), low[2].max(0)];
    let last = [
        high[0].min(dims[0] as i32 - 1),
        high[1].min(dims[1] as i32 - 1),
        high[2].min(dims[2] as i32 - 1),
    ];
    (first[0] <= last[0] && first[1] <= last[1] && first[2] <= last[2]).then_some((first, last))
}

/// Tells whether any solid cell of a grid posed by `pose` lies within a world
/// box. A sweep through the empty rooms of a building tries no pose of the
/// moving shape when its whole path is clear.
pub(crate) fn solid_within(voxels: &VoxelCollision, pose: &BoxPose, bounds: &Aabb) -> bool {
    let to_grid = pose.basis.transposed();
    let center = to_grid * ((bounds.min + bounds.max) * 0.5 - pose.center);
    let half = (bounds.max - bounds.min) * 0.5;
    let radius = Vec3::new(
        half.x * to_grid.x.x.abs() + half.y * to_grid.y.x.abs() + half.z * to_grid.z.x.abs(),
        half.x * to_grid.x.y.abs() + half.y * to_grid.y.y.abs() + half.z * to_grid.z.y.abs(),
        half.x * to_grid.x.z.abs() + half.y * to_grid.y.z.abs() + half.z * to_grid.z.z.abs(),
    );
    let Some((low, high)) = cell_range(voxels, center, radius, 0.0) else {
        return false;
    };
    (low[2]..=high[2]).any(|z| {
        (low[1]..=high[1]).any(|y| {
            let row = voxels.row_flags(y, z);
            voxels
                .surface_range(y, z, low[0], high[0])
                .any(|x| row[x as usize] & SOLID != 0)
        })
    })
}

/// The unit axes of the frame of the first grid.
const UNIT_AXES: [Vec3; 3] = [
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(0.0, 1.0, 0.0),
    Vec3::new(0.0, 0.0, 1.0),
];

/// Smallest dot product of a contact normal and a cell axis at which two
/// cells meet face to face.
const FACE_ALIGNED: f32 = 0.9998;

/// How much deeper than the least penetration a contact along open faces may
/// be, in cells.
const MAX_OPEN_AXIS_EXTRA: f32 = 0.25;

/// Marks a separating axis along which two cells do not meet face to face.
const NO_PATCH: u8 = 3;

/// One of the six face axes of two cells, with what a contact along it needs.
#[derive(Clone, Copy, Debug, Default)]
struct OpenAxis {
    /// The axis, in the frame of the first grid.
    axis: Vec3,
    /// Bit of the face of the first cell a contact leaves through, for a
    /// normal against the axis and for one along it.
    face_a: [u8; 2],
    /// Bit of the face of the second cell a contact enters through, for a
    /// normal against the axis and for one along it.
    face_b: [u8; 2],
    /// Reach of the first cell along the axis.
    reach_a: f32,
    /// Reach of the second cell along the axis.
    reach_b: f32,
}

/// Returns the bit of the face a direction, given in the axes of a cell,
/// points through the most.
fn dominant_face(local: Vec3) -> u8 {
    let (axis, value) = [(0_u8, local.x), (1, local.y), (2, local.z)]
        .into_iter()
        .fold((0_u8, 0.0_f32), |top, item| {
            if item.1.abs() > top.1.abs() {
                item
            } else {
                top
            }
        });
    axis * 2 + u8::from(value > 0.0)
}

/// Prepares the six face axes of a cell of each of two grids, as cubes at the
/// origin: `a` with the axes of the first grid and `b` turned as the second.
fn open_axes(a: &BoxPose, b: &BoxPose) -> [OpenAxis; 6] {
    let reach = |cube: &BoxPose, axis: Vec3| {
        axis.dot(cube.basis.x).abs() * cube.half_extents.x
            + axis.dot(cube.basis.y).abs() * cube.half_extents.y
            + axis.dot(cube.basis.z).abs() * cube.half_extents.z
    };
    let axes_b = [b.basis.x, b.basis.y, b.basis.z];
    let mut prepared = [OpenAxis::default(); 6];
    for (index, axis) in UNIT_AXES.iter().chain(axes_b.iter()).enumerate() {
        let entry = &mut prepared[index];
        entry.axis = *axis;
        entry.reach_a = reach(a, *axis);
        entry.reach_b = reach(b, *axis);
        for (side, normal) in [-*axis, *axis].into_iter().enumerate() {
            entry.face_a[side] = if index < 3 {
                (index * 2 + usize::from(normal.dot(*axis) > 0.0)) as u8
            } else {
                dominant_face(a.basis.transposed() * normal)
            };
            entry.face_b[side] = dominant_face(b.basis.transposed() * -normal);
        }
    }
    prepared
}

/// What every pair of cells of two voxel shapes shares: the cells of a grid
/// are all the same cube turned the same way, so the separating axes, the
/// reach of a cell along each and the faces each axis points through are
/// worked out once for the pair of shapes.
struct CellPair<'a> {
    /// The first grid, whose frame everything is in.
    first: &'a VoxelCollision,
    /// The second grid.
    second: &'a VoxelCollision,
    /// Pose of the second grid in the frame of the first.
    local: BoxPose,
    /// Turns a direction of the first grid into the frame of the second.
    to_b: Basis,
    /// Half the extent of the box around the cells of the second grid that
    /// a cell of the first can reach: the cell, half its sweep and the
    /// speculative distance, along the axes of the second grid.
    range_extent: Vec3,
    /// Half the sweep of the first grid in the frame of the second, the
    /// middle of the path of a cell.
    half_sweep_b: Vec3,
    /// Half the extent of the second grid.
    half_b_extents: Vec3,
    /// One over the cell edge of the second grid.
    inverse_b: f32,
    /// Centre of the first cell of the second grid in the frame of the
    /// first.
    origin_b: Vec3,
    /// Step between neighbouring cells of the second grid along its x, y and
    /// z axes, in the frame of the first.
    steps_b: [Vec3; 3],
    /// Centre of the first cell of the first grid.
    origin_a: Vec3,
    /// The cell edge of the first grid.
    size_a: f32,
    /// Half the edge of a cell of the first grid.
    half_a: f32,
    /// The shorter of the two cell edges.
    size: f32,
    /// Separation up to which a point is kept.
    speculative: f32,
    /// Distance of a cell centre of the second grid from the path of a cell
    /// centre of the first beyond which the cells are apart.
    reach: f32,
    /// How far the first grid moves relative to the second, in the frame of
    /// the first; its cells are tested against the cells near their path.
    sweep: Vec3,
    /// One over the squared length of the sweep, or zero for none.
    sweep_inverse: f32,
    /// Separating axes of two cells and their reach along each.
    cache: SeparationCache,
    /// For each separating axis, the axis of the first grid two cells meet
    /// face to face along, or [`NO_PATCH`].
    patch: [u8; 15],
    /// Reach of a cell of the second grid along each axis of the first.
    lateral_reach: [f32; 3],
    /// The six face axes of the two cells.
    open: [OpenAxis; 6],
}

/// The contact of two cells along their open faces alone.
struct OpenContact {
    /// Normal from the first cell to the second.
    normal: Vec3,
    /// Signed distance between the surfaces along the normal.
    separation: f32,
    /// Point halfway between the surfaces.
    point: Vec3,
}

impl<'a> CellPair<'a> {
    /// Prepares the cells of two grids, the second posed by `local` in the
    /// frame of the first, which moves by `look.sweep`, in its own frame, and
    /// keeps points `look.reach` farther apart than the speculative distance.
    fn new(
        first: &'a VoxelCollision,
        second: &'a VoxelCollision,
        local: &BoxPose,
        tolerances: &Tolerances,
        look: &Lookahead,
    ) -> Self {
        let half_a = first.size() * 0.5;
        let half_b = second.size() * 0.5;
        let cube_a = BoxPose {
            half_extents: Vec3::new(half_a, half_a, half_a),
            basis: Basis::IDENTITY,
            ..BoxPose::default()
        };
        let cube_b = BoxPose {
            half_extents: Vec3::new(half_b, half_b, half_b),
            basis: local.basis,
            ..BoxPose::default()
        };
        let cache = SeparationCache::new(&cube_a, &cube_b);
        let axes_b = [cube_b.basis.x, cube_b.basis.y, cube_b.basis.z];
        let mut patch = [NO_PATCH; 15];
        for (index, slot) in patch.iter_mut().enumerate().take(cache.count()) {
            let normal = cache.axis(index);
            let along = UNIT_AXES
                .iter()
                .position(|axis| axis.dot(normal).abs() > FACE_ALIGNED);
            if let Some(along) = along
                && axes_b
                    .iter()
                    .any(|axis| axis.dot(normal).abs() > FACE_ALIGNED)
            {
                *slot = along as u8;
            }
        }
        let lateral_reach = UNIT_AXES.map(|axis| {
            cube_b.half_extents.x * axis.dot(cube_b.basis.x).abs()
                + cube_b.half_extents.y * axis.dot(cube_b.basis.y).abs()
                + cube_b.half_extents.z * axis.dot(cube_b.basis.z).abs()
        });
        let to_b = local.basis.transposed();
        let around = if look.sweep == Vec3::ZERO {
            look.reach
        } else {
            0.0
        };
        let reach = (half_a + half_b) * SQRT_3 + tolerances.speculative_distance + around;
        let sweep_squared = look.sweep.dot(look.sweep);
        let half_sweep_b = to_b * look.sweep * 0.5;
        let spread = tolerances.speculative_distance + around;
        let size_b = second.size();
        Self {
            first,
            second,
            local: *local,
            to_b,
            range_extent: Vec3::new(
                half_a * (to_b.x.x.abs() + to_b.y.x.abs() + to_b.z.x.abs()) + spread,
                half_a * (to_b.x.y.abs() + to_b.y.y.abs() + to_b.z.y.abs()) + spread,
                half_a * (to_b.x.z.abs() + to_b.y.z.abs() + to_b.z.z.abs()) + spread,
            ) + absolute(half_sweep_b),
            half_sweep_b,
            half_b_extents: second.half_extents(),
            inverse_b: 1.0 / size_b,
            origin_b: local.center + local.basis * second.cell_center(0, 0, 0),
            steps_b: [
                local.basis.x * size_b,
                local.basis.y * size_b,
                local.basis.z * size_b,
            ],
            origin_a: first.cell_center(0, 0, 0),
            size_a: first.size(),
            half_a,
            size: first.size().min(size_b),
            speculative: tolerances.speculative_distance + look.reach,
            reach,
            sweep: look.sweep,
            sweep_inverse: if sweep_squared > 0.0 {
                1.0 / sweep_squared
            } else {
                0.0
            },
            cache,
            patch,
            lateral_reach,
            open: open_axes(&cube_a, &cube_b),
        }
    }

    /// Returns the corners of the region where two cells that meet face to
    /// face along the axis `along` of the first grid overlap, halfway between
    /// their surfaces, so that the contact is a patch with the extent of the
    /// cells and not a point at its middle. A patch of many cells then has
    /// its true corners among its candidates. `base` is the contact point of
    /// the two cells.
    fn patch_corners(
        &self,
        along: usize,
        center_a: Vec3,
        center_b: Vec3,
        base: Vec3,
    ) -> Option<[Vec3; 4]> {
        let sides = [(along + 1) % 3, (along + 2) % 3];
        let lateral = [UNIT_AXES[sides[0]], UNIT_AXES[sides[1]]];
        let mut span = [(0.0_f32, 0.0_f32); 2];
        for (slot, axis) in lateral.iter().enumerate() {
            let reach = self.lateral_reach[sides[slot]];
            let low = (center_a.dot(*axis) - self.half_a).max(center_b.dot(*axis) - reach);
            let high = (center_a.dot(*axis) + self.half_a).min(center_b.dot(*axis) + reach);
            if high <= low {
                return None;
            }
            span[slot] = (low, high);
        }
        let corner = |u: f32, v: f32| {
            base + lateral[0] * (u - base.dot(lateral[0])) + lateral[1] * (v - base.dot(lateral[1]))
        };
        Some([
            corner(span[0].1, span[1].1),
            corner(span[0].0, span[1].1),
            corner(span[0].0, span[1].0),
            corner(span[0].1, span[1].0),
        ])
    }

    /// Finds the contact of two cells along their open faces alone, for a
    /// pair whose axis of least penetration points through a face that
    /// touches another solid cell: a corner of one cell that sinks into the
    /// flat face of the other. It is kept only when that is not much deeper
    /// than the least penetration `best`, which keeps the contacts of cells
    /// side by side, whose open faces overlap completely, out.
    fn open_axis_contact(
        &self,
        (center_a, center_b): (Vec3, Vec3),
        best: f32,
        flags_a: u8,
        flags_b: u8,
    ) -> Option<OpenContact> {
        let apart = center_b - center_a;
        let mut found: Option<(usize, Vec3, f32)> = None;
        for (index, entry) in self.open.iter().enumerate() {
            let along = entry.axis.dot(apart) >= 0.0;
            let side = usize::from(along);
            if flags_a & (1 << entry.face_a[side]) == 0 || flags_b & (1 << entry.face_b[side]) == 0
            {
                continue;
            }
            let normal = if along { entry.axis } else { -entry.axis };
            let separation = apart.dot(normal) - entry.reach_a - entry.reach_b;
            if found.is_none_or(|top| separation > top.2) {
                found = Some((index, normal, separation));
            }
        }
        found
            .filter(|open| open.2 - best < MAX_OPEN_AXIS_EXTRA * self.size)
            .map(|(index, normal, separation)| {
                let entry = &self.open[index];
                OpenContact {
                    normal,
                    separation,
                    point: (center_a + center_b) * 0.5
                        + normal * ((entry.reach_a - entry.reach_b) * 0.5),
                }
            })
    }

    /// Returns the normal of a contact along a separating axis bent along the
    /// open faces of the two cells, or nothing when the contact is not
    /// through open faces. The answer depends on the axis, its direction and
    /// the faces alone, so it is worked out once for each combination a pair
    /// of shapes meets and kept in `found`.
    fn bent_normal(
        &self,
        (index, along, normal): (usize, bool, Vec3),
        flags_a: u8,
        flags_b: u8,
        cache: &mut BentCache,
    ) -> Option<Vec3> {
        let key = index as u32
            | u32::from(along) << 4
            | u32::from(flags_a & OPEN_FACES) << 5
            | u32::from(flags_b & OPEN_FACES) << 11;
        let slot = (key.wrapping_mul(0x9E37_79B1) >> (32 - BENT_NORMAL_BITS)) as usize;
        let entry = cache.entries[slot];
        if entry.stamp == cache.stamp && entry.key == key {
            return entry.normal;
        }
        let bent = open_normal(normal, flags_a, Some((&self.local.basis, flags_b)));
        cache.entries[slot] = BentNormal {
            stamp: cache.stamp,
            key,
            normal: bent,
        };
        bent
    }

    /// Tests one cell of the first grid against the cells of the second and
    /// appends the contact points through open faces to `found`. Returns the
    /// materials of two cells that sank deep into each other, which ends the
    /// scan.
    fn collide_cell(
        &self,
        cell: [i32; 3],
        flags: u8,
        found: &mut Scratch,
    ) -> Option<(Material, Material)> {
        let (first, other) = (self.first, self.second);
        let center_a =
            self.origin_a + Vec3::new(cell[0] as f32, cell[1] as f32, cell[2] as f32) * self.size_a;
        let center_b = self.to_b * (center_a - self.local.center) + self.half_sweep_b;
        let dims = other.dims();
        let lowest = (center_b - self.range_extent + self.half_b_extents) * self.inverse_b;
        let highest = (center_b + self.range_extent + self.half_b_extents) * self.inverse_b;
        let low = [
            floor_to_i32(lowest.x).max(0),
            floor_to_i32(lowest.y).max(0),
            floor_to_i32(lowest.z).max(0),
        ];
        let high = [
            floor_to_i32(highest.x).min(dims[0] as i32 - 1),
            floor_to_i32(highest.y).min(dims[1] as i32 - 1),
            floor_to_i32(highest.z).min(dims[2] as i32 - 1),
        ];
        if low[0] > high[0]
            || low[1] > high[1]
            || low[2] > high[2]
            || !other.surface_within(low, high)
        {
            return None;
        }
        let cell_a = cell_index(first.dims(), cell[0], cell[1], cell[2]);
        let material_a = first.material_at(cell[0], cell[1], cell[2]);
        let reach_squared = self.reach * self.reach;
        for z in low[2]..=high[2] {
            let layer = self.origin_b + self.steps_b[2] * z as f32;
            for y in low[1]..=high[1] {
                let row = layer + self.steps_b[1] * y as f32;
                let row_flags = other.row_flags(y, z);
                for x in other.surface_range(y, z, low[0], high[0]) {
                    let flags_b = row_flags[x as usize];
                    if flags_b & SOLID == 0 || flags_b & OPEN_FACES == 0 {
                        continue;
                    }
                    let center = row + self.steps_b[0] * x as f32;
                    let apart = center - center_a;
                    let off_path = if self.sweep_inverse > 0.0 {
                        let along = (apart.dot(self.sweep) * self.sweep_inverse).clamp(0.0, 1.0);
                        apart - self.sweep * along
                    } else {
                        apart
                    };
                    if off_path.dot(off_path) > reach_squared {
                        continue;
                    }
                    let Some((index, separation)) = self.cache.best_within(apart, self.speculative)
                    else {
                        continue;
                    };
                    let materials = (material_a, other.material_at(x, y, z));
                    if separation < -DEEP_OVERLAP_FRACTION * self.size {
                        return Some((*materials.0, *materials.1));
                    }
                    let (axis, along) = self.cache.oriented(index, apart);
                    let hash = feature_hash(cell_a, cell_index(other.dims(), x, y, z), 0);
                    let Some(normal) =
                        self.bent_normal((index, along, axis), flags, flags_b, &mut found.bent)
                    else {
                        if let Some(open) =
                            self.open_axis_contact((center_a, center), separation, flags, flags_b)
                            && open.separation <= self.speculative
                        {
                            found.add_point(FoundPoint {
                                candidate: Candidate {
                                    point: open.point,
                                    separation: open.separation,
                                    feature_id: hash ^ 0x5bd1_e995,
                                },
                                normal: open.normal,
                                materials,
                            });
                        }
                        continue;
                    };
                    let (reach_a, reach_b) = self.cache.radii(index);
                    let point = (center_a + center) * 0.5 + axis * ((reach_a - reach_b) * 0.5);
                    let corners = Some(self.patch[index])
                        .filter(|&along| along != NO_PATCH && normal.dot(axis) > 0.9999)
                        .and_then(|along| {
                            self.patch_corners(usize::from(along), center_a, center, point)
                        });
                    match corners {
                        Some(corners) => {
                            let corners = std::array::from_fn(|corner| Candidate {
                                point: corners[corner],
                                separation,
                                feature_id: hash ^ (corner as u32 + 1).wrapping_mul(0x9E37_79B1),
                            });
                            found.add_patch(&corners, normal, materials);
                        }
                        None => found.add_point(FoundPoint {
                            candidate: Candidate {
                                point,
                                separation: separation * normal.dot(axis),
                                feature_id: hash,
                            },
                            normal,
                            materials,
                        }),
                    }
                }
            }
        }
        None
    }
}

/// Appends the points of a cell pair's manifold whose normal survives the
/// open faces, with the normal bent along them.
fn push_points<'a>(
    result: &Manifold,
    size: f32,
    flags_a: u8,
    second: Option<(&Basis, u8)>,
    hash: u32,
    materials: (&'a Material, &'a Material),
    found: &mut Scratch,
) -> Option<(Material, Material)> {
    if result.point_count == 0 {
        return None;
    }
    let deepest = result.points[..result.point_count as usize]
        .iter()
        .fold(f32::MAX, |deepest, point| deepest.min(point.separation));
    if deepest < -DEEP_OVERLAP_FRACTION * size {
        return Some((*materials.0, *materials.1));
    }
    let normal = open_normal(result.normal, flags_a, second)?;
    let scale = normal.dot(result.normal);
    for point in &result.points[..result.point_count as usize] {
        found.add_point(FoundPoint {
            candidate: Candidate {
                point: point.point,
                separation: point.separation * scale,
                feature_id: hash ^ point.feature_id.wrapping_mul(0x27D4_EB2F),
            },
            normal,
            materials,
        });
    }
    None
}

/// Share of a cell a voxel shape must lie inside another, with no surface
/// cell of either meeting the other's, for the pair to be parted as sunk:
/// a thin piece pressed wholly into the thick inside of a wall touches no
/// open face, and would otherwise stay there.
const BURIED_FRACTION: f32 = 0.5;

/// Appends the contact points of the two bounding boxes, for shapes whose
/// cells sank deep into each other. Contacts through the open faces cannot say
/// which way to part bodies that overlap that far, since each side's cells
/// push the other way, so the bounding boxes are parted along their shallowest
/// axis. When that would push the first shape on along `heading`, its motion
/// relative to the second over the step, the way it sank in, they are parted
/// the other way along that axis instead, back the way it came: a thin body
/// driven past the middle of a thin floor goes back up, not through.
fn push_sunk_points(
    first: &VoxelCollision,
    (local, heading): (&BoxPose, Vec3),
    tolerances: &Tolerances,
    materials: &(Material, Material),
    found: &mut Scratch,
) {
    let bounds = BoxPose {
        half_extents: first.half_extents(),
        center: Vec3::ZERO,
        basis: Basis::IDENTITY,
    };
    let mut result = Manifold::default();
    collide_boxes(&bounds, local, tolerances, &mut result);
    let mut normal = result.normal;
    let mut shift = 0.0;
    let moved = heading.length();
    if moved > tolerances.linear_slop && normal.dot(heading) < -SUNK_REVERSAL_DOT * moved {
        let radius = |pose: &BoxPose| {
            pose.half_extents.x * normal.dot(pose.basis.x).abs()
                + pose.half_extents.y * normal.dot(pose.basis.y).abs()
                + pose.half_extents.z * normal.dot(pose.basis.z).abs()
        };
        let reach = radius(&bounds) + radius(local);
        let flipped = -local.center.dot(normal) - reach;
        let current = local.center.dot(normal) - reach;
        shift = flipped - current;
        normal = -normal;
    }
    for point in &result.points[..result.point_count as usize] {
        found.add_point(FoundPoint {
            candidate: Candidate {
                point: point.point,
                separation: point.separation + shift,
                feature_id: point.feature_id,
            },
            normal,
            materials: (&materials.0, &materials.1),
        });
    }
}

/// Least share of its motion that a sunk shape would be pushed on along for
/// it to be pushed back the way it came instead.
const SUNK_REVERSAL_DOT: f32 = 0.5;

/// Returns a collider with a voxel shape whose cells are all solid with one
/// material as the plain box it is.
fn solid_box(collider: Collider<'_>) -> Collider<'_> {
    match collider {
        Collider::Voxels(pose, voxels) => match voxels.solid_box_material() {
            Some(material) => Collider::Box(pose, material),
            None => collider,
        },
        Collider::Box(_, _) => collider,
    }
}

/// Collides two voxel shapes that are each their box, `a` and `b` with their
/// materials, as two boxes: one manifold, its normal from `a` to `b`, keeping
/// points `look.reach` farther apart than the speculative distance. Boxes
/// that sank more than half a cell, of size `cell`, into each other against
/// `look.heading` are parted back the way the first came, as
/// [`push_sunk_points`] parts sunk voxel shapes.
fn collide_solid_boxes(
    (pose_a, material_a): (&BoxPose, &Material),
    (pose_b, material_b): (&BoxPose, &Material),
    (tolerances, look): (&Tolerances, &Lookahead),
    cell: f32,
    previous: &[Manifold],
) -> Clusters {
    let kept = Tolerances {
        speculative_distance: tolerances.speculative_distance + look.reach + look.sweep.length(),
        ..*tolerances
    };
    let mut result = Clusters::default();
    let manifold = &mut result.manifolds[0];
    if let Some(old) = previous.first() {
        *manifold = *old;
    }
    collide_boxes(pose_a, pose_b, &kept, manifold);
    if manifold.point_count == 0 {
        return Clusters::default();
    }
    let deepest = manifold.points[..manifold.point_count as usize]
        .iter()
        .map(|point| point.separation)
        .fold(f32::MAX, f32::min);
    let moved = look.heading.length();
    if deepest < -DEEP_OVERLAP_FRACTION * cell
        && moved > tolerances.linear_slop
        && manifold.normal.dot(look.heading) < -SUNK_REVERSAL_DOT * moved
    {
        let shift = -2.0 * (pose_b.center - pose_a.center).dot(manifold.normal);
        for point in &mut manifold.points[..manifold.point_count as usize] {
            point.separation += shift;
        }
        manifold.normal = -manifold.normal;
        manifold.separating_axis = manifold.normal;
    }
    result.materials[0] = (*material_a, *material_b);
    result.count = 1;
    result
}

/// A contact normal bent along the open faces of two cells, kept while one
/// pair of shapes is scanned.
#[derive(Clone, Copy, Debug, Default)]
struct BentNormal {
    /// The scan the entry belongs to.
    stamp: u32,
    /// The separating axis, its direction and the open faces of both cells.
    key: u32,
    /// The bent normal, or nothing when the contact is not through open
    /// faces.
    normal: Option<Vec3>,
}

/// Number of bent normals kept while a pair of shapes is scanned.
const BENT_NORMALS: usize = 1 << BENT_NORMAL_BITS;

/// Bits of the hash that pick the slot of a bent normal.
const BENT_NORMAL_BITS: u32 = 8;

/// The bent normals of the pair of shapes being scanned, by a hash of their
/// key; a memo of [`CellPair::bent_normal`].
#[derive(Debug, Default)]
struct BentCache {
    /// The entries.
    entries: Vec<BentNormal>,
    /// Number of the current pair, which marks its entries. Never zero while
    /// a pair is scanned.
    stamp: u32,
}

impl BentCache {
    /// Forgets the entries of the previous pair.
    fn reset(&mut self) {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 || self.entries.len() != BENT_NORMALS {
            self.entries.clear();
            self.entries.resize(BENT_NORMALS, BentNormal::default());
            self.stamp = 1;
        }
    }
}

/// Reusable contact buffers for a block of voxel shape pairs.
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    /// Clusters whose allocated candidate buffers survive each pair.
    clusters: Vec<Cluster>,
    /// Number of clusters used by the current pair.
    count: usize,
    /// Distance used by candidate reduction.
    speculative_distance: f32,
    /// Indices of the current clusters ordered by depth.
    order: Vec<usize>,
    /// Bent normals of the current pair.
    bent: BentCache,
    /// The parts of a split scan, reused from scan to scan.
    parts: Vec<Mutex<Part>>,
    /// What a large scan found out about the blocks of the grid it walks,
    /// reused from scan to scan.
    near: Vec<u8>,
}

impl Scratch {
    /// Clears the pair while retaining candidate storage.
    fn reset(&mut self, speculative_distance: f32) {
        self.count = 0;
        self.speculative_distance = speculative_distance;
        self.order.clear();
        self.bent.reset();
    }

    /// Groups a point by normal. A group that outgrows its buffer keeps only
    /// its outermost points from then on.
    fn add_point(&mut self, point: FoundPoint<'_>) {
        let index = self.cluster_for(point.normal, point.materials);
        self.record(index, &point.candidate, point.normal, point.materials);
    }

    /// Hands the points another scratch kept to this one, group by group in
    /// the order the groups were started, each with the normal and materials
    /// of its deepest point.
    fn absorb(&mut self, other: &mut Scratch) {
        for index in 0..other.count {
            let cluster = &mut other.clusters[index];
            if let Some(extremes) = &cluster.extremes {
                extremes.collect(&mut cluster.points);
            }
            let materials = cluster.materials;
            for candidate in &cluster.points {
                self.add_point(FoundPoint {
                    candidate: *candidate,
                    normal: cluster.normal,
                    materials: (&materials.0, &materials.1),
                });
            }
        }
    }

    /// Groups the four corners of a patch, which share a normal and a
    /// separation, as four points in order would be grouped: they all go to
    /// the group the first goes to, which is looked up once.
    fn add_patch(
        &mut self,
        corners: &[Candidate; 4],
        normal: Vec3,
        materials: (&Material, &Material),
    ) {
        let index = self.cluster_for(normal, materials);
        for corner in corners {
            self.record(index, corner, normal, materials);
        }
    }

    /// Returns the index of the group of points whose normal is closest to
    /// `normal`, within [`CLUSTER_DOT`], starting a new group when none is.
    fn cluster_for(&mut self, normal: Vec3, materials: (&Material, &Material)) -> usize {
        let mut target = None;
        let mut best = CLUSTER_DOT;
        for (index, cluster) in self.clusters[..self.count].iter().enumerate() {
            let dot = cluster.normal.dot(normal);
            if dot > best {
                best = dot;
                target = Some(index);
            }
        }
        if let Some(index) = target {
            return index;
        }
        let index = self.count;
        self.count += 1;
        if index == self.clusters.len() {
            self.clusters.push(Cluster {
                normal,
                deepest: f32::MAX,
                materials: (*materials.0, *materials.1),
                points: Vec::with_capacity(MAX_CLUSTER_CANDIDATES),
                extremes: None,
            });
        }
        let cluster = &mut self.clusters[index];
        cluster.normal = normal;
        cluster.deepest = f32::MAX;
        cluster.materials = (*materials.0, *materials.1);
        cluster.points.clear();
        cluster.extremes = None;
        index
    }

    /// Adds a point to a group, which takes its normal and materials when it
    /// is the deepest so far.
    fn record(
        &mut self,
        index: usize,
        candidate: &Candidate,
        normal: Vec3,
        materials: (&Material, &Material),
    ) {
        let cluster = &mut self.clusters[index];
        if candidate.separation < cluster.deepest {
            cluster.deepest = candidate.separation;
            cluster.normal = normal;
            cluster.materials = (*materials.0, *materials.1);
        }
        if let Some(extremes) = &mut cluster.extremes {
            extremes.add(candidate);
            return;
        }
        if cluster.points.len() == MAX_CLUSTER_CANDIDATES {
            let mut extremes = Extremes::new(cluster.normal);
            for kept in &cluster.points {
                extremes.add(kept);
            }
            extremes.add(candidate);
            cluster.extremes = Some(extremes);
            return;
        }
        cluster.points.push(*candidate);
    }

    /// Lists at most four clusters in depth order, keeping discovery order on ties.
    fn order_clusters(&mut self) {
        self.order.extend(0..self.count);
        self.order.sort_by(|&a, &b| {
            self.clusters[a]
                .deepest
                .total_cmp(&self.clusters[b].deepest)
        });
        self.order.truncate(MAX_CLUSTERS);
    }
}

/// Collides the solid cells of `first` against `second` and returns one
/// manifold per distinct contact normal, in world space with the normal
/// pointing from the first shape to the second.
///
/// `previous` lists the manifolds of the pair from the last step: a new
/// manifold whose normal agrees with one of them takes its accumulated
/// impulses for the points with matching feature ids.
pub fn collide_voxels(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    previous: &[Manifold],
) -> Clusters {
    collide_voxels_with_scratch(
        first,
        second,
        tolerances,
        previous,
        &mut Scratch::default(),
        (None, &Lookahead::default()),
    )
}

/// Fraction of a cell added to the reach of a row cull, so that rounding
/// never drops a cell the exact test of the cell would have kept.
const CULL_SLACK: f32 = 0.01;

/// Finds the cells of a row of a grid that can lie within reach of a box, so
/// that a scan skips the rest of the row without visiting it.
///
/// The centre of a cell moves along a line as its x index grows, and the
/// cells within reach of the box are those whose centre lies in the box grown
/// by the extent of a cell and the reach: an interval of the line.
struct RowCull {
    /// Centre of the first cell of the first row of the first layer, in the
    /// frame of the box and from its centre.
    base: Vec3,
    /// Half extents of the box grown by the extent of a cell along the axes
    /// of the box, the reach and the slack.
    extent: Vec3,
    /// Movement of a cell centre in the frame of the box for each cell along
    /// a row, for each row and for each layer.
    steps: [Vec3; 3],
    /// One over the movement along a row on each axis of the box; zero for
    /// an axis the row does not move along.
    inverse: Vec3,
}

impl RowCull {
    /// Prepares the rows of `voxels` against a box posed by `local` in the
    /// frame of the grid, for cells that matter within `reach` of the box.
    fn new(voxels: &VoxelCollision, local: &BoxPose, reach: f32) -> Self {
        let to_box = local.basis.transposed();
        let size = voxels.size();
        let half = size * 0.5;
        let grow = reach + CULL_SLACK * size;
        let step = to_box * Vec3::new(size, 0.0, 0.0);
        let inverse = |along: f32| {
            if along.abs() < 1e-9 { 0.0 } else { 1.0 / along }
        };
        Self {
            base: to_box * (voxels.cell_center(0, 0, 0) - local.center),
            extent: Vec3::new(
                local.half_extents.x
                    + half * (to_box.x.x.abs() + to_box.y.x.abs() + to_box.z.x.abs())
                    + grow,
                local.half_extents.y
                    + half * (to_box.x.y.abs() + to_box.y.y.abs() + to_box.z.y.abs())
                    + grow,
                local.half_extents.z
                    + half * (to_box.x.z.abs() + to_box.y.z.abs() + to_box.z.z.abs())
                    + grow,
            ),
            steps: [
                step,
                to_box * Vec3::new(0.0, size, 0.0),
                to_box * Vec3::new(0.0, 0.0, size),
            ],
            inverse: Vec3::new(inverse(step.x), inverse(step.y), inverse(step.z)),
        }
    }

    /// Returns the first and last x index of the cells of the row `y`, `z`
    /// that can lie within reach of the box; the first is above the last when
    /// none can. The slack of the cull covers what the row's place loses to
    /// rounding, so no cell the exact test of a cell would keep is left out.
    fn span(&self, y: i32, z: i32) -> (i32, i32) {
        let start = self.base + self.steps[1] * y as f32 + self.steps[2] * z as f32;
        let mut low = -f32::MAX;
        let mut high = f32::MAX;
        for (position, inverse, extent) in [
            (start.x, self.inverse.x, self.extent.x),
            (start.y, self.inverse.y, self.extent.y),
            (start.z, self.inverse.z, self.extent.z),
        ] {
            if inverse == 0.0 {
                if position.abs() > extent {
                    return (1, 0);
                }
                continue;
            }
            let enter = (-extent - position) * inverse;
            let leave = (extent - position) * inverse;
            low = low.max(enter.min(leave));
            high = high.min(enter.max(leave));
        }
        (
            ceil_to_i32(low - CULL_SLACK),
            floor_to_i32(high + CULL_SLACK),
        )
    }
}

/// The cells of a grid against one box, given in the frame of the grid: the
/// separating axes of a cell and the box and their reach along each, worked
/// out once, so that a cell is tested by its offset from the box alone.
struct CellBox {
    /// Separating axes of a cell and the box.
    cache: SeparationCache,
    /// Centre of the box in the frame of the grid.
    center: Vec3,
    /// Half the edge of a cell.
    half: f32,
}

impl CellBox {
    /// Prepares the cells of `voxels` against a box posed by `local` in the
    /// frame of the grid.
    fn new(voxels: &VoxelCollision, local: &BoxPose) -> Self {
        let half = voxels.size() * 0.5;
        let cube = BoxPose {
            half_extents: Vec3::new(half, half, half),
            basis: Basis::IDENTITY,
            ..BoxPose::default()
        };
        let turned = BoxPose {
            center: Vec3::ZERO,
            ..*local
        };
        Self {
            cache: SeparationCache::new(&cube, &turned),
            center: local.center,
            half,
        }
    }

    /// Tests one cell against the box and appends its contact points through
    /// open faces to `found`: the four corners of the face of the cell that
    /// meets a face of the box square on, and otherwise the corner of the
    /// cell that reaches deepest along the normal. Returns the materials of
    /// the two when the cell sank deep into the box.
    fn collide_cell(
        &self,
        voxels: &VoxelCollision,
        (cell, flags): ([i32; 3], u8),
        material: &Material,
        speculative: f32,
        found: &mut Scratch,
    ) -> Option<(Material, Material)> {
        let center = voxels.cell_center(cell[0], cell[1], cell[2]);
        let apart = self.center - center;
        let (index, separation) = self.cache.best_within(apart, speculative)?;
        let material_a = voxels.material_at(cell[0], cell[1], cell[2]);
        let (normal, _) = self.cache.oriented(index, apart);
        let mut result = Manifold {
            normal,
            ..Manifold::default()
        };
        let face = UNIT_AXES
            .iter()
            .position(|axis| axis.dot(normal).abs() > FACE_ALIGNED);
        match face {
            Some(along) => {
                let sides = [UNIT_AXES[(along + 1) % 3], UNIT_AXES[(along + 2) % 3]];
                let base = center + normal * (self.half + separation * 0.5);
                for (corner, (u, v)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                    .into_iter()
                    .enumerate()
                {
                    let point = &mut result.points[corner];
                    point.point = base + (sides[0] * u + sides[1] * v) * self.half;
                    point.separation = separation;
                    point.feature_id = corner as u32 + 1;
                }
                result.point_count = 4;
            }
            None => {
                let reach =
                    Vec3::new(normal.x.signum(), normal.y.signum(), normal.z.signum()) * self.half;
                let point = &mut result.points[0];
                point.point = center + reach + normal * (separation * 0.5);
                point.separation = separation;
                point.feature_id = 5;
                result.point_count = 1;
            }
        }
        push_points(
            &result,
            voxels.size(),
            flags,
            None,
            feature_hash(cell_index(voxels.dims(), cell[0], cell[1], cell[2]), 0, 0),
            (material_a, material),
            found,
        )
    }
}

/// Rows of cells from which a scan is split into parts.
const SPLIT_ROWS: usize = 2048;

/// Rows of cells of a part of a split scan.
const ROWS_PER_PART: usize = 256;

/// A scan of the solid cells of a voxel shape against a collider, prepared
/// once and walked in rows, the rows of a layer in order and the layers in
/// order, all at once or a range of rows at a time.
struct Scan<'a> {
    /// The grid walked.
    voxels: &'a VoxelCollision,
    /// What its cells are tested against.
    second: Collider<'a>,
    /// Pose of the collider in the frame of the grid.
    local: BoxPose,
    /// What the cells of two voxel shapes share, against a voxel shape.
    pair: Option<CellPair<'a>>,
    /// What the cells share against a box.
    cell_box: Option<CellBox>,
    /// The first and last cell of the grid within reach of the collider.
    range: Option<([i32; 3], [i32; 3])>,
    /// The cull of the rows.
    cull: RowCull,
    /// The blocks of the grid a large scan against a voxel shape asks about
    /// before it walks their cells.
    blocks: Option<BlockNear<'a>>,
    /// Collision tolerances, with the speculative distance of the points
    /// kept.
    tolerances: Tolerances,
    /// Relative motion of the grid over the step, in its own frame.
    heading: Vec3,
    /// Whether two cells sunk deep into each other end the scan, for the
    /// shapes to be parted as boxes; otherwise such cells are passed over.
    stop_deep: bool,
}

impl<'a> Scan<'a> {
    /// Prepares the scan of the grid of `first` against `second`, the grid
    /// moving by `look.sweep` in world space relative to the collider, or
    /// nothing when no cell of the grid lies within reach of the collider,
    /// before anything of the cells is prepared.
    fn new(
        first: (&BoxPose, &'a VoxelCollision),
        second: &Collider<'a>,
        tolerances: &Tolerances,
        look: &Lookahead,
    ) -> Option<Self> {
        let (pose_a, voxels) = first;
        let local = relative_pose(pose_a, second.pose());
        let sweep = pose_a.basis.transposed() * look.sweep;
        let mut swept = local;
        swept.center = local.center - sweep * 0.5;
        swept.half_extents = local.half_extents + absolute(local.basis.transposed() * sweep) * 0.5;
        let bounds = box_aabb(&swept);
        let center = (bounds.min + bounds.max) * 0.5;
        let radius = (bounds.max - bounds.min) * 0.5;
        let heading = pose_a.basis.transposed() * look.heading;
        let around = if look.sweep == Vec3::ZERO {
            look.reach
        } else {
            0.0
        };
        let range = cell_range(
            voxels,
            center,
            radius,
            tolerances.speculative_distance + around,
        )?;
        if voxels.solid_box_material().is_none() && !voxels.surface_within(range.0, range.1) {
            return None;
        }
        let in_frame = Lookahead {
            sweep,
            reach: look.reach,
            heading,
            checked: look.checked,
            fixed: look.fixed,
        };
        let pair = match second {
            Collider::Voxels(_, other) => {
                Some(CellPair::new(voxels, other, &local, tolerances, &in_frame))
            }
            Collider::Box(_, _) => None,
        };
        let cell_box = match second {
            Collider::Box(_, _) => Some(CellBox::new(voxels, &local)),
            _ => None,
        };
        let blocks = pair.as_ref().and_then(|pair| {
            BlockNear::new(
                voxels,
                pair.second,
                &pair.local,
                (pair.range_extent, pair.half_sweep_b),
                range,
            )
        });
        Some(Self {
            voxels,
            second: *second,
            local,
            pair,
            cell_box,
            range: Some(range),
            cull: RowCull::new(voxels, &swept, tolerances.speculative_distance + around),
            blocks,
            tolerances: Tolerances {
                speculative_distance: tolerances.speculative_distance + look.reach,
                ..*tolerances
            },
            heading,
            stop_deep: !look.fixed || comparable_boxes(pose_a, second.pose()),
        })
    }

    /// Returns the number of rows the scan walks.
    fn rows(&self) -> usize {
        self.range.map_or(0, |(low, high)| {
            (high[2] - low[2] + 1) as usize * (high[1] - low[1] + 1) as usize
        })
    }

    /// Tests the cells of a range of rows and hands their contact points to
    /// `found`. Returns the materials of two cells that sank deep into each
    /// other, which ends the scan.
    fn walk(&self, rows: Range<usize>, found: &mut Scratch) -> Option<(Material, Material)> {
        let (low, high) = self.range?;
        let per_layer = (high[1] - low[1] + 1) as usize;
        let mut states = std::mem::take(&mut found.near);
        states.clear();
        states.resize(
            self.blocks.as_ref().map_or(0, BlockNear::count),
            BLOCK_UNKNOWN,
        );
        let mut deep = None;
        'rows: for row in rows {
            let z = low[2] + (row / per_layer) as i32;
            let y = low[1] + (row % per_layer) as i32;
            let surface = self.voxels.surface_range(y, z, low[0], high[0]);
            if surface.is_empty() {
                continue;
            }
            let (first, last) = self.cull.span(y, z);
            let end = (*surface.end()).min(last);
            let mut x = (*surface.start()).max(first);
            while x <= end {
                if let Some(blocks) = &self.blocks
                    && !blocks.near(&mut states, [x, y, z])
                {
                    x = BlockNear::past(x);
                    continue;
                }
                let flags = self.voxels.flags_at(x, y, z);
                if flags & SOLID != 0 && flags & OPEN_FACES != 0 {
                    let sunk = match (&self.pair, &self.cell_box, self.second) {
                        (Some(pair), _, _) => pair.collide_cell([x, y, z], flags, found),
                        (None, Some(cell_box), Collider::Box(_, material)) => cell_box
                            .collide_cell(
                                self.voxels,
                                ([x, y, z], flags),
                                material,
                                self.tolerances.speculative_distance,
                                found,
                            ),
                        (None, _, _) => None,
                    };
                    if sunk.is_some() && self.stop_deep {
                        deep = sunk;
                        break 'rows;
                    }
                }
                x += 1;
            }
        }
        found.near = states;
        deep
    }

    /// Walks every row into `scratch`. A scan of [`SPLIT_ROWS`] rows or more
    /// is split into parts of [`ROWS_PER_PART`] rows, on `pool` when it is
    /// given: each part groups the points it finds in a scratch of its own,
    /// and the points each part kept are handed to `scratch` in row order.
    /// Which scans are split follows from the rows alone, so the result does
    /// not depend on the pool, and a part keeps a bounded number of points
    /// however many cells it meets.
    fn walk_all(&self, scratch: &mut Scratch, pool: Option<&Pool>) -> Option<(Material, Material)> {
        let rows = self.rows();
        if rows < SPLIT_ROWS {
            return self.walk(0..rows, scratch);
        }
        let speculative = scratch.speculative_distance;
        let count = rows.div_ceil(ROWS_PER_PART);
        let mut parts = std::mem::take(&mut scratch.parts);
        if parts.len() < count {
            parts.resize_with(count, Mutex::default);
        }
        blocks::run_split(pool, count, 1, |range| {
            for index in range {
                let mut part = parts[index].lock().unwrap_or_else(PoisonError::into_inner);
                part.found.reset(speculative);
                let start = index * ROWS_PER_PART;
                part.deep = self.walk(start..rows.min(start + ROWS_PER_PART), &mut part.found);
            }
        });
        let mut deep = None;
        for part in &mut parts[..count] {
            let part = part.get_mut().unwrap_or_else(PoisonError::into_inner);
            if part.deep.is_some() {
                deep = part.deep;
                break;
            }
            scratch.absorb(&mut part.found);
        }
        scratch.parts = parts;
        deep
    }
}

/// What a part of a split scan found, kept between scans so that a split
/// scan allocates nothing once the parts have grown.
#[derive(Debug, Default)]
struct Part {
    /// The points it kept.
    found: Scratch,
    /// The materials of two cells that sank deep into each other, which end
    /// the scan.
    deep: Option<(Material, Material)>,
}

/// How far a scan of a moving voxel shape looks: the shape moves by `sweep`
/// in world space relative to the other during the step, and points up to
/// `reach` farther apart than the speculative distance are kept. The cells
/// of the other are looked up along the path of each cell, so a scan that
/// looks ahead costs in proportion to how far it looks and not its cube;
/// without a sweep, they are looked up all round, `reach` farther.
/// `heading` is the relative motion of the shape over the whole step, which
/// says which way to part two shapes that sank deep into each other.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Lookahead {
    /// Relative motion of the shape walked that the scan looks along.
    pub sweep: Vec3,
    /// Extra speculative distance.
    pub reach: f32,
    /// Relative motion of the shape walked over the step.
    pub heading: Vec3,
    /// Whether the caller found the two shapes within reach of each other,
    /// so that the scan need not test their boxes again.
    pub checked: bool,
    /// Whether one of the two shapes is static: a rigid shape sunk deep into
    /// a static one larger all round is pushed out by its cells, not parted
    /// as boxes.
    pub fixed: bool,
}

impl Lookahead {
    /// Returns the lookahead seen from the other shape: the motions
    /// reversed.
    fn reversed(&self) -> Self {
        Self {
            sweep: -self.sweep,
            reach: self.reach,
            heading: -self.heading,
            checked: self.checked,
            fixed: self.fixed,
        }
    }
}

/// Returns a vector of the absolute values of the components of another.
fn absolute(vector: Vec3) -> Vec3 {
    Vec3::new(vector.x.abs(), vector.y.abs(), vector.z.abs())
}

/// Most times larger the volume of one bounding box may be than the other's
/// for two shapes that sank deep into each other to be parted as their boxes
/// whatever their shapes.
const COMPARABLE_VOLUME: f32 = 2.0;

/// Tells whether two shapes that sank deep into each other are parted as
/// their boxes: when the boxes are close in size, or when the larger is a
/// slab no thicker than the smaller is wide, a floor or a wall, whose box is
/// its solid. A larger box all round, a whole building around a crumb, says
/// nothing of the way out, and the scan keeps the points of the cells that
/// meet instead, which push the smaller shape out through its nearest open
/// face.
fn comparable_boxes(a: &BoxPose, b: &BoxPose) -> bool {
    let volume = |pose: &BoxPose| {
        (pose.half_extents.x * pose.half_extents.y * pose.half_extents.z).max(1.0e-9)
    };
    let (small, large) = if volume(a) <= volume(b) {
        (a, b)
    } else {
        (b, a)
    };
    let thinnest = large
        .half_extents
        .x
        .min(large.half_extents.y)
        .min(large.half_extents.z);
    let widest = small
        .half_extents
        .x
        .max(small.half_extents.y)
        .max(small.half_extents.z);
    volume(large) <= COMPARABLE_VOLUME * volume(small) || thinnest <= widest
}

/// Collides a voxel pair using reusable candidate buffers, scanning a pair
/// with many rows of cells on `pool` when it is given, and looking ahead as
/// `look` asks. A grid whose cells are all solid with one material is its
/// box: two such grids meet as two boxes, and a scan walks only the cells of
/// the other grid against the box. When the scan looks ahead, two such grids
/// still walk the cells of the first against the box of the second, whose
/// many points hold a fast thin shape that turns as it strikes far better
/// than the one face or edge two boxes meet at.
pub(crate) fn collide_voxels_with_scratch(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    previous: &[Manifold],
    scratch: &mut Scratch,
    (pool, look): (Option<&Pool>, &Lookahead),
) -> Clusters {
    let (pose_a, voxels_a) = first;
    let ahead = look.reach > 0.0 || look.sweep != Vec3::ZERO;
    let second = &solid_box(*second);
    if let Some(material_a) = voxels_a.solid_box_material() {
        match *second {
            Collider::Box(pose_b, material_b) if !ahead => {
                return collide_solid_boxes(
                    (pose_a, material_a),
                    (pose_b, material_b),
                    (tolerances, look),
                    voxels_a.size(),
                    previous,
                );
            }
            Collider::Voxels(pose_b, voxels_b) => {
                return collide_box_voxels_with_scratch(
                    (pose_a, material_a),
                    (pose_b, voxels_b),
                    tolerances,
                    previous,
                    scratch,
                    (pool, look),
                );
            }
            Collider::Box(_, _) => {}
        }
    }
    let kept = Tolerances {
        speculative_distance: tolerances.speculative_distance + look.reach,
        ..*tolerances
    };
    if !look.checked
        && boxes_parted_beyond(
            pose_a,
            second.pose(),
            kept.speculative_distance + look.sweep.length(),
        )
    {
        return Clusters::default();
    }
    let Some(scan) = Scan::new(first, second, tolerances, look) else {
        return Clusters::default();
    };
    scratch.reset(kept.speculative_distance);
    let comparable = !look.fixed || comparable_boxes(pose_a, second.pose());
    let deep = scan.walk_all(scratch, pool).filter(|_| comparable);
    let buried = || {
        comparable
            && scratch.count == 0
            && !boxes_parted_beyond(pose_a, second.pose(), -BURIED_FRACTION * voxels_a.size())
            && sinks_into(
                first,
                second,
                tolerances,
                -BURIED_FRACTION * voxels_a.size(),
            )
    };
    let deep = deep.or_else(|| buried().then(|| (Material::default(), Material::default())));
    if let Some(materials) = deep {
        scratch.reset(kept.speculative_distance);
        push_sunk_points(
            voxels_a,
            (&scan.local, scan.heading),
            &kept,
            &materials,
            scratch,
        );
    }
    let mut result = Clusters::default();
    scratch.order_clusters();
    for &index in &scratch.order {
        let cluster = &mut scratch.clusters[index];
        let slot = result.count;
        let manifold = &mut result.manifolds[slot];
        let normal = pose_a.basis * cluster.normal;
        if let Some(extremes) = &cluster.extremes {
            extremes.collect(&mut cluster.points);
        }
        let count = cluster.points.len();
        reduce_candidates(
            &mut cluster.points,
            count,
            cluster.normal,
            kept.speculative_distance,
            manifold,
        );
        if manifold.point_count == 0 {
            continue;
        }
        for point in &mut manifold.points[..manifold.point_count as usize] {
            point.point = pose_a.center + pose_a.basis * point.point;
        }
        manifold.normal = normal;
        manifold.separating_axis = normal;
        if let Some(old) = previous
            .iter()
            .find(|old| old.point_count > 0 && old.normal.dot(normal) > CONTINUITY_DOT)
        {
            warm_start(old, manifold);
        }
        result.materials[slot] = cluster.materials;
        result.count += 1;
    }
    result
}

/// Gives the points of a new manifold the accumulated impulses of the points
/// of the previous manifold of the same contact: a point takes those of the
/// point with its feature id, and otherwise of the nearest point within half a
/// cell that no other took. The reduction to four points may pick other cells
/// as the body moves, and the impulses should follow the place.
pub fn carry_impulses(previous: &Manifold, manifold: &mut Manifold) {
    warm_start(previous, manifold);
    let old_count = previous.point_count as usize;
    let mut used = [false; manifold::MAX_POINTS as usize];
    for point in &manifold.points[..manifold.point_count as usize] {
        if point.persisted {
            for (index, old) in previous.points[..old_count].iter().enumerate() {
                if old.feature_id == point.feature_id {
                    used[index] = true;
                }
            }
        }
    }
    let reach = CARRY_REACH * CARRY_REACH;
    for point in &mut manifold.points[..manifold.point_count as usize] {
        if point.persisted {
            continue;
        }
        let mut best = None;
        let mut best_distance = reach;
        for (index, old) in previous.points[..old_count].iter().enumerate() {
            let apart = old.point - point.point;
            let distance = apart.dot(apart);
            if !used[index] && distance < best_distance {
                best_distance = distance;
                best = Some(index);
            }
        }
        if let Some(index) = best {
            used[index] = true;
            point.normal_impulse = previous.points[index].normal_impulse;
            point.persisted = true;
        }
    }
}

/// How far a point of the previous manifold may lie from a new point and still
/// hand it its impulse, in metres.
const CARRY_REACH: f32 = 0.05;

/// Collides a box against the solid cells of a voxel shape, as
/// [`collide_voxels`] with the shapes in the other order: the manifolds point
/// from the box to the voxel shape.
pub fn collide_box_voxels(
    boxed: (&BoxPose, &Material),
    voxels: (&BoxPose, &VoxelCollision),
    tolerances: &Tolerances,
    previous: &[Manifold],
) -> Clusters {
    collide_box_voxels_with_scratch(
        boxed,
        voxels,
        tolerances,
        previous,
        &mut Scratch::default(),
        (None, &Lookahead::default()),
    )
}

/// Collides a box and voxel grid using reusable candidate buffers, scanning
/// on `pool` as [`collide_voxels_with_scratch`] does.
pub(crate) fn collide_box_voxels_with_scratch(
    boxed: (&BoxPose, &Material),
    voxels: (&BoxPose, &VoxelCollision),
    tolerances: &Tolerances,
    previous: &[Manifold],
    scratch: &mut Scratch,
    (pool, look): (Option<&Pool>, &Lookahead),
) -> Clusters {
    let mut result = collide_voxels_with_scratch(
        voxels,
        &Collider::Box(boxed.0, boxed.1),
        tolerances,
        &[],
        scratch,
        (pool, &look.reversed()),
    );
    for index in 0..result.count {
        result.manifolds[index] = flip_manifold(&result.manifolds[index]);
        let manifold = &mut result.manifolds[index];
        if let Some(old) = previous
            .iter()
            .find(|old| old.point_count > 0 && old.normal.dot(manifold.normal) > CONTINUITY_DOT)
        {
            warm_start(old, manifold);
        }
        let (voxel, plain) = result.materials[index];
        result.materials[index] = (plain, voxel);
    }
    result
}

/// Returns a manifold seen from the other shape: the normal reversed. Points
/// and impulses are unchanged.
fn flip_manifold(manifold: &Manifold) -> Manifold {
    let mut flipped = *manifold;
    flipped.normal = -manifold.normal;
    flipped.separating_axis = -manifold.separating_axis;
    flipped
}

/// How many times cheaper, by [`walked_cells`], the smaller of two grids must
/// be to walk before a scan walks it instead of the larger.
const WALK_SWITCH: f32 = 4.0;

/// The number of cells of a grid, solid or not.
fn cell_count(voxels: &VoxelCollision) -> u64 {
    voxels
        .dims()
        .iter()
        .map(|&cells| u64::from(cells))
        .product()
}

/// Collides two voxel shapes and returns one manifold per distinct contact
/// normal, in world space with the normal pointing from `a` to `b`.
///
/// A scan walks the cells of one grid inside the bounds of the other and
/// looks the cells of the other up around each. It walks the grid of more
/// cells, whose rows within the bounds of a small piece are read in a
/// stretch, unless [`walked_cells`] finds the other far cheaper to walk: a
/// falling tower beside a small building walks the building's cells, not its
/// own hundreds of thousands. Of two grids that are each their box, the
/// larger is walked against the box of the smaller, whose many points hold a
/// fast thin slab better. The scan runs on `pool` as
/// [`collide_voxels_with_scratch`] does.
///
/// Before either walk is weighed, the grid of more cells is asked whether it
/// has any surface under the box of the other, grown by all the scan could
/// reach, first by its blocks and then cell by cell: a crumb in the air of a
/// room of a building, or one a hand above its floor, which is most of the
/// pairs after a blast, is done there.
pub(crate) fn collide_voxel_pair_with_scratch(
    a: (&BoxPose, &VoxelCollision),
    b: (&BoxPose, &VoxelCollision),
    tolerances: &Tolerances,
    scratch: &mut Scratch,
    (pool, look): (Option<&Pool>, &Lookahead),
) -> Clusters {
    let (large, small) = if cell_count(b.1) <= cell_count(a.1) {
        (a, b)
    } else {
        (b, a)
    };
    let reach = tolerances.speculative_distance + look.reach + look.sweep.length();
    if large.1.solid_box_material().is_none()
        && (!surface_reached(large, small.0, reach + large.1.size())
            || !surface_cell_reached(large, small.0, reach))
    {
        return Clusters::default();
    }
    let walk_a = if a.1.solid_box_material().is_some() && b.1.solid_box_material().is_some() {
        cell_count(b.1) <= cell_count(a.1)
    } else {
        walks_first(a, b)
    };
    if walk_a {
        return collide_voxels_with_scratch(
            a,
            &Collider::Voxels(b.0, b.1),
            tolerances,
            &[],
            scratch,
            (pool, look),
        );
    }
    let mut result = collide_voxels_with_scratch(
        b,
        &Collider::Voxels(a.0, a.1),
        tolerances,
        &[],
        scratch,
        (pool, &look.reversed()),
    );
    for index in 0..result.count {
        result.manifolds[index] = flip_manifold(&result.manifolds[index]);
        let (second, first) = result.materials[index];
        result.materials[index] = (first, second);
    }
    result
}

/// Estimates how many cells a walk of a grid visits against the box of
/// another shape: the stretches of its rows between their first and last
/// surface cells that lie within the box of the other, which is what a walk
/// reads.
fn walked_cells(walker: (&BoxPose, &VoxelCollision), other: &BoxPose) -> f32 {
    let (pose, voxels) = walker;
    let bounds = box_aabb(other);
    let to_grid = pose.basis.transposed();
    let center = to_grid * ((bounds.min + bounds.max) * 0.5 - pose.center);
    let half = (bounds.max - bounds.min) * 0.5;
    let radius = Vec3::new(
        half.x * to_grid.x.x.abs() + half.y * to_grid.y.x.abs() + half.z * to_grid.z.x.abs(),
        half.x * to_grid.x.y.abs() + half.y * to_grid.y.y.abs() + half.z * to_grid.z.y.abs(),
        half.x * to_grid.x.z.abs() + half.y * to_grid.y.z.abs() + half.z * to_grid.z.z.abs(),
    );
    let Some((low, high)) = cell_range(voxels, center, radius, 0.0) else {
        return 0.0;
    };
    let mut cells = 0_u64;
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            let row = voxels.surface_range(y, z, low[0], high[0]);
            cells += (row.end() - row.start() + 1).max(0) as u64;
        }
    }
    cells as f32
}

/// Grids of fewer cells than this, against another grid of fewer, are walked
/// by size alone, without estimating the cost of either walk.
const ESTIMATE_CELLS: u64 = 65_536;

/// Tells whether a scan of two grids walks the first: the grid of more cells,
/// unless one is large and [`walked_cells`] finds the other far cheaper to
/// walk, as a crumb beside a building or a falling tower beside a small
/// building is. The choice follows from the two grids and their poses alone.
fn walks_first(a: (&BoxPose, &VoxelCollision), b: (&BoxPose, &VoxelCollision)) -> bool {
    let (count_a, count_b) = (cell_count(a.1), cell_count(b.1));
    let larger_a = count_b <= count_a;
    if count_a.max(count_b) < ESTIMATE_CELLS {
        return larger_a;
    }
    let (cost_a, cost_b) = (walked_cells(a, b.0), walked_cells(b, a.0));
    if larger_a {
        cost_a <= WALK_SWITCH * cost_b
    } else {
        WALK_SWITCH * cost_a < cost_b
    }
}

/// Tells whether a surface cell of a grid may lie within `reach` of the box
/// of another shape: whether the cells of the grid its box covers hold any
/// open face at all.
fn surface_reached(grid: (&BoxPose, &VoxelCollision), other: &BoxPose, reach: f32) -> bool {
    let local = relative_pose(grid.0, other);
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    cell_range(grid.1, center, radius, reach)
        .is_some_and(|(low, high)| grid.1.surface_within(low, high))
}

/// Most cells of a grid [`surface_cell_reached`] looks through before it
/// answers that one may be reached without looking.
const MAX_CELLS_ASKED: i64 = 4096;

/// Tells whether a surface cell of a grid lies within `reach` of the box of
/// another shape on every axis of the grid, by looking at the cells. A no is
/// certain; under a box of more than [`MAX_CELLS_ASKED`] cells the answer is
/// yes without a look.
fn surface_cell_reached(grid: (&BoxPose, &VoxelCollision), other: &BoxPose, reach: f32) -> bool {
    let local = relative_pose(grid.0, other);
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    let Some((low, high)) = cell_range(grid.1, center, radius, reach) else {
        return false;
    };
    let cells = (0..3)
        .map(|axis| i64::from(high[axis] - low[axis] + 1))
        .product::<i64>();
    if cells > MAX_CELLS_ASKED {
        return true;
    }
    (low[2]..=high[2]).any(|z| {
        (low[1]..=high[1]).any(|y| {
            let row = grid.1.row_flags(y, z);
            grid.1
                .surface_range(y, z, low[0], high[0])
                .any(|x| row[x as usize] & OPEN_FACES != 0)
        })
    })
}

/// Tells whether any solid cell of `first` sinks into `second` by more than
/// `depth`, stopping at the first that does. Closed faces are not considered:
/// cells that touch have no depth. Of two voxel shapes the one walked is the
/// one [`walks_first`] picks; the answer does not depend on which. Two voxel
/// shapes of which the one of more cells has no surface under the box of
/// the other are told apart before either walk is weighed.
pub fn sinks_into(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    depth: f32,
) -> bool {
    let second = &solid_box(*second);
    if let Some(material) = first.1.solid_box_material() {
        return match *second {
            Collider::Box(pose, _) => !boxes_parted_beyond(first.0, pose, depth),
            Collider::Voxels(pose, other) => sinks_walking(
                (pose, other),
                &Collider::Box(first.0, material),
                tolerances,
                depth,
            ),
        };
    }
    if let Collider::Voxels(pose, other) = *second {
        let (large, small) = if cell_count(first.1) <= cell_count(other) {
            ((pose, other), first.0)
        } else {
            (first, pose)
        };
        if !surface_reached(large, small, tolerances.speculative_distance) {
            return false;
        }
        if !walks_first(first, (pose, other)) {
            return sinks_walking(
                (pose, other),
                &Collider::Voxels(first.0, first.1),
                tolerances,
                depth,
            );
        }
    }
    sinks_walking(first, second, tolerances, depth)
}

/// Tells whether any solid cell of `first` sinks into `second` by more than
/// `depth`, as [`sinks_into`] does, walking the cells of `first`. A second
/// shape that is the box of its grid is given as that box.
fn sinks_walking(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    depth: f32,
) -> bool {
    let (pose_a, voxels_a) = first;
    if boxes_parted_beyond(pose_a, second.pose(), depth) {
        return false;
    }
    let local = relative_pose(pose_a, second.pose());
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    let Some((low, high)) = cell_range(voxels_a, center, radius, tolerances.speculative_distance)
    else {
        return false;
    };
    if !voxels_a.surface_within(low, high) {
        return false;
    }
    let half = voxels_a.size() * 0.5;
    let separation_cache = match second {
        Collider::Voxels(_, other) => cell_separation_cache(voxels_a, other, &local.basis),
        Collider::Box(_, _) => SeparationCache::new(
            &BoxPose {
                half_extents: Vec3::new(half, half, half),
                basis: Basis::IDENTITY,
                ..BoxPose::default()
            },
            &BoxPose {
                center: Vec3::ZERO,
                ..local
            },
        ),
    };
    let cull = RowCull::new(voxels_a, &local, tolerances.speculative_distance);
    let blocks = match second {
        Collider::Voxels(_, other) => {
            let to_b = local.basis.transposed();
            let reach = tolerances.speculative_distance;
            let extent = axis_reach(&to_b) * half + Vec3::new(reach, reach, reach);
            BlockNear::new(voxels_a, other, &local, (extent, Vec3::ZERO), (low, high))
        }
        Collider::Box(_, _) => None,
    };
    let mut states = vec![0_u8; blocks.as_ref().map_or(0, BlockNear::count)];
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            let surface = voxels_a.surface_range(y, z, low[0], high[0]);
            if surface.is_empty() {
                continue;
            }
            let (first, last) = cull.span(y, z);
            let end = (*surface.end()).min(last);
            let mut x = (*surface.start()).max(first);
            while x <= end {
                if let Some(blocks) = &blocks
                    && !blocks.near(&mut states, [x, y, z])
                {
                    x = BlockNear::past(x);
                    continue;
                }
                let flags = voxels_a.flags_at(x, y, z);
                if flags & SOLID != 0 && flags & OPEN_FACES != 0 {
                    let cube = BoxPose {
                        half_extents: Vec3::new(half, half, half),
                        center: voxels_a.cell_center(x, y, z),
                        basis: Basis::IDENTITY,
                    };
                    if cell_sinks(&cube, second, &local, tolerances, depth, &separation_cache) {
                        return true;
                    }
                }
                x += 1;
            }
        }
    }
    false
}

/// The reach along each axis of a frame of a cube of half a unit turned by
/// the rows of `to_frame`: the sums of the absolute values of its columns.
fn axis_reach(to_frame: &Basis) -> Vec3 {
    Vec3::new(
        to_frame.x.x.abs() + to_frame.y.x.abs() + to_frame.z.x.abs(),
        to_frame.x.y.abs() + to_frame.y.y.abs() + to_frame.z.y.abs(),
        to_frame.x.z.abs() + to_frame.y.z.abs() + to_frame.z.z.abs(),
    )
}

/// Cells along a side of the blocks a large scan asks about at once, as a
/// power of two.
const NEAR_BLOCK_SHIFT: i32 = 2;

/// Cells in the stretch of a grid a scan walks from which it asks block by
/// block whether the other grid is near; a smaller scan asks cell by cell.
const NEAR_BLOCKS_FROM: i64 = 4096;

/// A block whose answer is not worked out yet, one with a surface of the
/// other grid within reach and one without.
const BLOCK_UNKNOWN: u8 = 0;
/// A block with a surface of the other grid within reach of one of its cells.
const BLOCK_NEAR: u8 = 1;
/// A block none of whose cells can reach a surface of the other grid.
const BLOCK_FAR: u8 = 2;

/// Tells, for blocks of cells of a grid that is walked against another,
/// whether any cell of a block can have a surface cell of the other grid
/// within its reach, so that a large piece of which a corner is near a
/// building is walked at that corner and passed over elsewhere a block at a
/// time. A block is asked about once; the answers are kept in a list the
/// caller holds.
struct BlockNear<'a> {
    /// The grid that is not walked.
    other: &'a VoxelCollision,
    /// Turns a direction of the walked grid into the frame of the other.
    to_other: Basis,
    /// The middle of the other grid in the frame of the walked one.
    center: Vec3,
    /// What is added to the place of a cell in the frame of the other grid:
    /// the middle of the path of a cell that is swept.
    shift: Vec3,
    /// The centre of the first cell of the walked grid.
    origin: Vec3,
    /// The cell edge of the walked grid.
    size: f32,
    /// How far from the middle of a block, along the axes of the other grid,
    /// a cell of the other grid can lie and be reached by a cell of the block.
    extent: Vec3,
    /// The first block of the stretch that is walked.
    low: [i32; 3],
    /// Blocks along each axis of that stretch.
    dims: [i32; 3],
}

impl<'a> BlockNear<'a> {
    /// Prepares the blocks of the cells from `range.0` through `range.1` of
    /// `walked` against `other`, posed by `local` in the frame of the walked
    /// grid, or nothing when the stretch is small. A cell reaches the cells
    /// of the other grid within `reach.0` of its own place there, along the
    /// axes of the other grid, moved by `reach.1`.
    fn new(
        walked: &VoxelCollision,
        other: &'a VoxelCollision,
        local: &BoxPose,
        reach: (Vec3, Vec3),
        range: ([i32; 3], [i32; 3]),
    ) -> Option<Self> {
        let (first, last) = range;
        let cells: i64 = (0..3)
            .map(|axis| i64::from(last[axis] - first[axis] + 1))
            .product();
        if cells < NEAR_BLOCKS_FROM {
            return None;
        }
        let to_other = local.basis.transposed();
        let low = first.map(|cell| cell >> NEAR_BLOCK_SHIFT);
        let side = (1 << NEAR_BLOCK_SHIFT) as f32;
        Some(Self {
            other,
            to_other,
            center: local.center,
            shift: reach.1,
            origin: walked.cell_center(0, 0, 0),
            size: walked.size(),
            extent: reach.0 + axis_reach(&to_other) * (0.5 * (side - 1.0) * walked.size()),
            low,
            dims: [0, 1, 2].map(|axis| (last[axis] >> NEAR_BLOCK_SHIFT) - low[axis] + 1),
        })
    }

    /// The number of blocks, which is the length of the list of answers.
    fn count(&self) -> usize {
        (self.dims[0] * self.dims[1] * self.dims[2]) as usize
    }

    /// The first cell along a row past the block that holds the cell `x`.
    const fn past(x: i32) -> i32 {
        ((x >> NEAR_BLOCK_SHIFT) + 1) << NEAR_BLOCK_SHIFT
    }

    /// Whether a cell of the block that holds `cell`, a cell of the stretch,
    /// can reach a surface cell of the other grid; `states` holds the
    /// answers so far, [`BLOCK_UNKNOWN`] for a block not yet asked about.
    fn near(&self, states: &mut [u8], cell: [i32; 3]) -> bool {
        let block = cell.map(|at| at >> NEAR_BLOCK_SHIFT);
        let within = [0, 1, 2].map(|axis| block[axis] - self.low[axis]);
        let slot = ((within[2] * self.dims[1] + within[1]) * self.dims[0] + within[0]) as usize;
        if states[slot] != BLOCK_UNKNOWN {
            return states[slot] == BLOCK_NEAR;
        }
        let middle = 0.5 * ((1 << NEAR_BLOCK_SHIFT) as f32 - 1.0);
        let at = self.origin
            + Vec3::new(
                (block[0] << NEAR_BLOCK_SHIFT) as f32 + middle,
                (block[1] << NEAR_BLOCK_SHIFT) as f32 + middle,
                (block[2] << NEAR_BLOCK_SHIFT) as f32 + middle,
            ) * self.size;
        let there = self.to_other * (at - self.center) + self.shift;
        let dims = self.other.dims();
        let low = self.other.cell_of(there - self.extent);
        let high = self.other.cell_of(there + self.extent);
        let first = [low[0].max(0), low[1].max(0), low[2].max(0)];
        let last = [
            high[0].min(dims[0] as i32 - 1),
            high[1].min(dims[1] as i32 - 1),
            high[2].min(dims[2] as i32 - 1),
        ];
        let near =
            (0..3).all(|axis| first[axis] <= last[axis]) && self.other.surface_within(first, last);
        states[slot] = if near { BLOCK_NEAR } else { BLOCK_FAR };
        near
    }
}

/// Tells whether a cube sinks into a collider by more than `depth`.
/// `separation_cache` holds the axes of the cube and the box of a plain
/// collider, or of a cell of a voxel collider.
fn cell_sinks(
    cube: &BoxPose,
    second: &Collider<'_>,
    local: &BoxPose,
    tolerances: &Tolerances,
    depth: f32,
    separation_cache: &SeparationCache,
) -> bool {
    match second {
        Collider::Box(_, _) => separation_cache.closer_than(local.center - cube.center, depth),
        Collider::Voxels(_, other) => {
            let to_b = local.basis.transposed();
            let center_b = to_b * (cube.center - local.center);
            let half = cube.half_extents.x;
            let radius = Vec3::new(
                half * (to_b.x.x.abs() + to_b.y.x.abs() + to_b.z.x.abs()),
                half * (to_b.x.y.abs() + to_b.y.y.abs() + to_b.z.y.abs()),
                half * (to_b.x.z.abs() + to_b.y.z.abs() + to_b.z.z.abs()),
            );
            let Some((low, high)) =
                cell_range(other, center_b, radius, tolerances.speculative_distance)
            else {
                return false;
            };
            if !other.surface_within(low, high) {
                return false;
            }
            let half_b = other.size() * 0.5;
            let reach = (half + half_b) * SQRT_3;
            for z in low[2]..=high[2] {
                for y in low[1]..=high[1] {
                    for x in other.surface_range(y, z, low[0], high[0]) {
                        let flags_b = other.flags_at(x, y, z);
                        if flags_b & SOLID == 0 || flags_b & OPEN_FACES == 0 {
                            continue;
                        }
                        let center = local.center + local.basis * other.cell_center(x, y, z);
                        let apart = center - cube.center;
                        if apart.dot(apart) > reach * reach {
                            continue;
                        }
                        let sinks = separation_cache.closer_than(apart, depth);
                        if sinks {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }
}
