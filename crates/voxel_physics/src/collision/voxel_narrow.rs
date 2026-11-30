//! Voxel narrowphase: the solid cells of a voxel shape against a box or
//! against another voxel shape, grouped into manifolds by contact normal.
//!
//! Only cells with an open face are visited, so the interior of a body costs
//! nothing. Each pair of cells is tested as two cubes with the box
//! narrowphase, and a contact whose normal points through a face that touches
//! another solid cell is discarded or bent along the faces that are open, so
//! a body does not catch on the seams between cells of a flat surface.

use crate::material::Material;
use crate::voxels::{OPEN_FACES, SOLID, VoxelCollision};
use voxel_math::{Basis, Vec3, ceil_to_i32, floor_to_i32};

use crate::collision::narrow_phase::{
    Candidate, SeparationCache, perpendicular, reduce_candidates, warm_start,
};
use crate::collision::{
    BoxPose, Manifold, Tolerances, box_aabb, box_separation, boxes_parted_beyond, collide_boxes,
    manifold,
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

/// Tests one cell of a grid against a box, given in the frame of the grid,
/// and appends the contact points through open faces to `found`. Returns the
/// materials of the two when the cell sank deep into the box.
fn collide_cell_box(
    first: &VoxelCollision,
    cell: [i32; 3],
    flags: u8,
    (local, material): (&BoxPose, &Material),
    tolerances: &Tolerances,
    found: &mut Scratch,
) -> Option<(Material, Material)> {
    let size = first.size();
    let half = size * 0.5;
    let cube = BoxPose {
        half_extents: Vec3::new(half, half, half),
        center: first.cell_center(cell[0], cell[1], cell[2]),
        basis: Basis::IDENTITY,
    };
    let cell_a = cell_index(first.dims(), cell[0], cell[1], cell[2]);
    let material_a = first.material_at(cell[0], cell[1], cell[2]);
    let mut result = Manifold::default();
    collide_boxes(&cube, local, tolerances, &mut result);
    push_points(
        &result,
        size,
        flags,
        None,
        feature_hash(cell_a, 0, 0),
        (material_a, material),
        found,
    )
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
    local: &'a BoxPose,
    /// Turns a direction of the first grid into the frame of the second.
    to_b: Basis,
    /// Half the extent of a cell of the first grid along the axes of the
    /// second.
    radius: Vec3,
    /// Half the edge of a cell of the first grid.
    half_a: f32,
    /// The shorter of the two cell edges.
    size: f32,
    /// Separation up to which a point is kept.
    speculative: f32,
    /// Squared distance of two cell centres beyond which the cells are apart.
    reach_squared: f32,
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
    /// frame of the first.
    fn new(
        first: &'a VoxelCollision,
        second: &'a VoxelCollision,
        local: &'a BoxPose,
        tolerances: &Tolerances,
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
        let reach = (half_a + half_b) * SQRT_3 + tolerances.speculative_distance;
        Self {
            first,
            second,
            local,
            to_b,
            radius: Vec3::new(
                half_a * (to_b.x.x.abs() + to_b.y.x.abs() + to_b.z.x.abs()),
                half_a * (to_b.x.y.abs() + to_b.y.y.abs() + to_b.z.y.abs()),
                half_a * (to_b.x.z.abs() + to_b.y.z.abs() + to_b.z.z.abs()),
            ),
            half_a,
            size: first.size().min(second.size()),
            speculative: tolerances.speculative_distance,
            reach_squared: reach * reach,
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
        found: &mut Scratch,
    ) -> Option<Vec3> {
        let key = index as u32
            | u32::from(along) << 4
            | u32::from(flags_a & OPEN_FACES) << 5
            | u32::from(flags_b & OPEN_FACES) << 11;
        let slot = (key.wrapping_mul(0x9E37_79B1) >> 26) as usize;
        let entry = found.bent[slot];
        if entry.stamp == found.stamp && entry.key == key {
            return entry.normal;
        }
        let bent = open_normal(normal, flags_a, Some((&self.local.basis, flags_b)));
        found.bent[slot] = BentNormal {
            stamp: found.stamp,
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
        let (first, other, local) = (self.first, self.second, self.local);
        let center_a = first.cell_center(cell[0], cell[1], cell[2]);
        let center_b = self.to_b * (center_a - local.center);
        let (low, high) = cell_range(other, center_b, self.radius, self.speculative)?;
        let cell_a = cell_index(first.dims(), cell[0], cell[1], cell[2]);
        let material_a = first.material_at(cell[0], cell[1], cell[2]);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in other.surface_range(y, z, low[0], high[0]) {
                    let flags_b = other.flags_at(x, y, z);
                    if flags_b & SOLID == 0 || flags_b & OPEN_FACES == 0 {
                        continue;
                    }
                    let center = local.center + local.basis * other.cell_center(x, y, z);
                    let apart = center - center_a;
                    if apart.dot(apart) > self.reach_squared {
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
                        self.bent_normal((index, along, axis), flags, flags_b, found)
                    else {
                        if let Some(open) =
                            self.open_axis_contact((center_a, center), separation, flags, flags_b)
                            && open.separation <= self.speculative
                        {
                            found.push(FoundPoint {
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
                            for (corner, point) in corners.into_iter().enumerate() {
                                found.push(FoundPoint {
                                    candidate: Candidate {
                                        point,
                                        separation,
                                        feature_id: hash
                                            ^ (corner as u32 + 1).wrapping_mul(0x9E37_79B1),
                                    },
                                    normal,
                                    materials,
                                });
                            }
                        }
                        None => found.push(FoundPoint {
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
        found.push(FoundPoint {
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

/// Appends the contact points of the two bounding boxes, for shapes whose
/// cells sank deep into each other. Contacts through the open faces cannot say
/// which way to part bodies that overlap that far, since each side's cells
/// push the other way, so the bounding boxes are parted along their shallowest
/// axis.
fn push_sunk_points(
    first: &VoxelCollision,
    local: &BoxPose,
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
    for point in &result.points[..result.point_count as usize] {
        found.push(FoundPoint {
            candidate: Candidate {
                point: point.point,
                separation: point.separation,
                feature_id: point.feature_id,
            },
            normal: result.normal,
            materials: (&materials.0, &materials.1),
        });
    }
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
const BENT_NORMALS: usize = 64;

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
    /// Bent normals of the current pair, by a hash of their key.
    bent: Vec<BentNormal>,
    /// Number of the current pair, which marks its bent normals. Never zero
    /// while a pair is scanned.
    stamp: u32,
}

impl Scratch {
    /// Clears the pair while retaining candidate storage.
    fn reset(&mut self, speculative_distance: f32) {
        self.count = 0;
        self.speculative_distance = speculative_distance;
        self.order.clear();
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 || self.bent.len() != BENT_NORMALS {
            self.bent.clear();
            self.bent.resize(BENT_NORMALS, BentNormal::default());
            self.stamp = 1;
        }
    }

    /// Groups a point by normal. A group that outgrows its buffer keeps only
    /// its outermost points from then on.
    fn push(&mut self, point: FoundPoint<'_>) {
        let mut target = None;
        let mut best = CLUSTER_DOT;
        for (index, cluster) in self.clusters[..self.count].iter().enumerate() {
            let dot = cluster.normal.dot(point.normal);
            if dot > best {
                best = dot;
                target = Some(index);
            }
        }
        let index = match target {
            Some(index) => index,
            None => {
                let index = self.count;
                self.count += 1;
                if index == self.clusters.len() {
                    self.clusters.push(Cluster {
                        normal: point.normal,
                        deepest: f32::MAX,
                        materials: (*point.materials.0, *point.materials.1),
                        points: Vec::with_capacity(MAX_CLUSTER_CANDIDATES),
                        extremes: None,
                    });
                }
                let cluster = &mut self.clusters[index];
                cluster.normal = point.normal;
                cluster.deepest = f32::MAX;
                cluster.materials = (*point.materials.0, *point.materials.1);
                cluster.points.clear();
                cluster.extremes = None;
                index
            }
        };
        let cluster = &mut self.clusters[index];
        if point.candidate.separation < cluster.deepest {
            cluster.deepest = point.candidate.separation;
            cluster.normal = point.normal;
            cluster.materials = (*point.materials.0, *point.materials.1);
        }
        if let Some(extremes) = &mut cluster.extremes {
            extremes.add(&point.candidate);
            return;
        }
        if cluster.points.len() == MAX_CLUSTER_CANDIDATES {
            let mut extremes = Extremes::new(cluster.normal);
            for candidate in &cluster.points {
                extremes.add(candidate);
            }
            extremes.add(&point.candidate);
            cluster.extremes = Some(extremes);
            return;
        }
        cluster.points.push(point.candidate);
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
    collide_voxels_with_scratch(first, second, tolerances, previous, &mut Scratch::default())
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

/// Collides a voxel pair using reusable candidate buffers.
pub(crate) fn collide_voxels_with_scratch(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    previous: &[Manifold],
    scratch: &mut Scratch,
) -> Clusters {
    let (pose_a, voxels_a) = first;
    if boxes_parted_beyond(pose_a, second.pose(), tolerances.speculative_distance) {
        return Clusters::default();
    }
    let local = relative_pose(pose_a, second.pose());
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    scratch.reset(tolerances.speculative_distance);
    let pair = match second {
        Collider::Voxels(_, other) => Some(CellPair::new(voxels_a, other, &local, tolerances)),
        Collider::Box(_, _) => None,
    };
    let mut deep = None;
    if let Some((low, high)) = cell_range(voxels_a, center, radius, tolerances.speculative_distance)
    {
        let cull = RowCull::new(voxels_a, &local, tolerances.speculative_distance);
        'cells: for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                let surface = voxels_a.surface_range(y, z, low[0], high[0]);
                if surface.is_empty() {
                    continue;
                }
                let (first, last) = cull.span(y, z);
                for x in (*surface.start()).max(first)..=(*surface.end()).min(last) {
                    let flags = voxels_a.flags_at(x, y, z);
                    if flags & SOLID == 0 || flags & OPEN_FACES == 0 {
                        continue;
                    }
                    deep = match (&pair, second) {
                        (Some(pair), _) => pair.collide_cell([x, y, z], flags, scratch),
                        (None, Collider::Box(_, material)) => collide_cell_box(
                            voxels_a,
                            [x, y, z],
                            flags,
                            (&local, material),
                            tolerances,
                            scratch,
                        ),
                        (None, Collider::Voxels(_, _)) => None,
                    };
                    if deep.is_some() {
                        break 'cells;
                    }
                }
            }
        }
    }
    if let Some(materials) = deep {
        scratch.reset(tolerances.speculative_distance);
        push_sunk_points(voxels_a, &local, tolerances, &materials, scratch);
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
            tolerances.speculative_distance,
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
    collide_box_voxels_with_scratch(boxed, voxels, tolerances, previous, &mut Scratch::default())
}

/// Collides a box and voxel grid using reusable candidate buffers.
pub(crate) fn collide_box_voxels_with_scratch(
    boxed: (&BoxPose, &Material),
    voxels: (&BoxPose, &VoxelCollision),
    tolerances: &Tolerances,
    previous: &[Manifold],
    scratch: &mut Scratch,
) -> Clusters {
    let mut result = collide_voxels_with_scratch(
        voxels,
        &Collider::Box(boxed.0, boxed.1),
        tolerances,
        &[],
        scratch,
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
/// cells: the few rows of a building that a piece of rubble lies within are
/// read in a stretch and are mostly empty, while walking the rubble would
/// look into the building around every cell of it. Which grid is walked
/// follows from the two grids alone, so a pair is scanned the same way every
/// step and its feature ids stay.
pub(crate) fn collide_voxel_pair_with_scratch(
    a: (&BoxPose, &VoxelCollision),
    b: (&BoxPose, &VoxelCollision),
    tolerances: &Tolerances,
    scratch: &mut Scratch,
) -> Clusters {
    if cell_count(b.1) <= cell_count(a.1) {
        return collide_voxels_with_scratch(
            a,
            &Collider::Voxels(b.0, b.1),
            tolerances,
            &[],
            scratch,
        );
    }
    let mut result =
        collide_voxels_with_scratch(b, &Collider::Voxels(a.0, a.1), tolerances, &[], scratch);
    for index in 0..result.count {
        result.manifolds[index] = flip_manifold(&result.manifolds[index]);
        let (second, first) = result.materials[index];
        result.materials[index] = (first, second);
    }
    result
}

/// Tells whether any solid cell of `first` sinks into `second` by more than
/// `depth`, stopping at the first that does. Closed faces are not considered:
/// cells that touch have no depth. Of two voxel shapes the grid of more
/// cells is the one walked, as in [`collide_voxel_pair_with_scratch`]; the
/// answer does not depend on which.
pub fn sinks_into(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    depth: f32,
) -> bool {
    if let Collider::Voxels(pose, other) = second
        && cell_count(other) > cell_count(first.1)
    {
        return sinks_into(
            (pose, other),
            &Collider::Voxels(first.0, first.1),
            tolerances,
            depth,
        );
    }
    let (pose_a, voxels_a) = first;
    let local = relative_pose(pose_a, second.pose());
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    let Some((low, high)) = cell_range(voxels_a, center, radius, tolerances.speculative_distance)
    else {
        return false;
    };
    let half = voxels_a.size() * 0.5;
    let separation_cache = match second {
        Collider::Voxels(_, other) => Some(cell_separation_cache(voxels_a, other, &local.basis)),
        Collider::Box(_, _) => None,
    };
    let cull = RowCull::new(voxels_a, &local, tolerances.speculative_distance);
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            let surface = voxels_a.surface_range(y, z, low[0], high[0]);
            if surface.is_empty() {
                continue;
            }
            let (first, last) = cull.span(y, z);
            for x in (*surface.start()).max(first)..=(*surface.end()).min(last) {
                let flags = voxels_a.flags_at(x, y, z);
                if flags & SOLID == 0 || flags & OPEN_FACES == 0 {
                    continue;
                }
                let cube = BoxPose {
                    half_extents: Vec3::new(half, half, half),
                    center: voxels_a.cell_center(x, y, z),
                    basis: Basis::IDENTITY,
                };
                if cell_sinks(
                    &cube,
                    second,
                    &local,
                    tolerances,
                    depth,
                    separation_cache.as_ref(),
                ) {
                    return true;
                }
            }
        }
    }
    false
}

/// Tells whether a cube sinks into a collider by more than `depth`.
/// `separation_cache` holds the axes of the cube and a cell of a voxel
/// collider.
fn cell_sinks(
    cube: &BoxPose,
    second: &Collider<'_>,
    local: &BoxPose,
    tolerances: &Tolerances,
    depth: f32,
    separation_cache: Option<&SeparationCache>,
) -> bool {
    match second {
        Collider::Box(_, _) => box_separation(cube, local).distance < depth,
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
                        let sinks = separation_cache.map_or_else(
                            || {
                                let cube_b = BoxPose {
                                    half_extents: Vec3::new(half_b, half_b, half_b),
                                    center,
                                    basis: local.basis,
                                };
                                box_separation(cube, &cube_b).distance < depth
                            },
                            |cache| cache.closer_than(apart, depth),
                        );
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
