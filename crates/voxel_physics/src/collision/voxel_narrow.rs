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
use voxel_math::{Basis, Vec3};

use crate::collision::narrow_phase::{Candidate, SeparationCache, reduce_candidates, warm_start};
use crate::collision::{
    BoxPose, Manifold, Tolerances, box_aabb, box_separation, collide_boxes, manifold,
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

/// Most contact points of one manifold kept before they are reduced.
const MAX_CLUSTER_CANDIDATES: usize = 64;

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
struct FoundPoint {
    /// The point, its separation and its feature id.
    candidate: Candidate,
    /// Normal from the first shape to the second.
    normal: Vec3,
    /// Materials of the two cells.
    materials: (Material, Material),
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
    /// The points.
    points: Vec<Candidate>,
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

/// Tests one cell of the first grid against the second collider and appends
/// the contact points through open faces to `found`.
fn collide_cell(
    first: &VoxelCollision,
    cell: [i32; 3],
    flags: u8,
    second: &Collider<'_>,
    local: &BoxPose,
    tolerances: &Tolerances,
    separation_cache: Option<&SeparationCache>,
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
    let material_a = *first.material_at(cell[0], cell[1], cell[2]);
    match second {
        Collider::Box(_, material) => {
            let mut result = Manifold::default();
            collide_boxes(&cube, local, tolerances, &mut result);
            push_points(
                &result,
                size,
                flags,
                None,
                feature_hash(cell_a, 0, 0),
                (material_a, **material),
                found,
            )
        }
        Collider::Voxels(_, other) => {
            let to_b = local.basis.transposed();
            let center_b = to_b * (cube.center - local.center);
            let radius = Vec3::new(
                half * (to_b.x.x.abs() + to_b.y.x.abs() + to_b.z.x.abs()),
                half * (to_b.x.y.abs() + to_b.y.y.abs() + to_b.z.y.abs()),
                half * (to_b.x.z.abs() + to_b.y.z.abs() + to_b.z.z.abs()),
            );
            let (low, high) = cell_range(other, center_b, radius, tolerances.speculative_distance)?;
            let mut deep = None;
            let half_b = other.size() * 0.5;
            let reach = (half + half_b) * SQRT_3 + tolerances.speculative_distance;
            let reach_squared = reach * reach;
            for z in low[2]..=high[2] {
                for y in low[1]..=high[1] {
                    for x in other.surface_range(y, z, low[0], high[0]) {
                        let flags_b = other.flags_at(x, y, z);
                        if flags_b & SOLID == 0 || flags_b & OPEN_FACES == 0 {
                            continue;
                        }
                        let center = local.center + local.basis * other.cell_center(x, y, z);
                        let apart = center - cube.center;
                        if apart.dot(apart) > reach_squared {
                            continue;
                        }
                        let cube_b = BoxPose {
                            half_extents: Vec3::new(half_b, half_b, half_b),
                            center,
                            basis: local.basis,
                        };
                        let separation = separation_cache.map_or_else(
                            || box_separation(&cube, &cube_b),
                            |cache| cache.separation(apart),
                        );
                        if separation.distance > tolerances.speculative_distance {
                            continue;
                        }
                        let contact = CubeContact {
                            normal: separation.axis,
                            separation: separation.distance,
                            point: cube_contact_point(&cube, &cube_b, separation.axis),
                            corners: overlap_corners(&cube, &cube_b, separation.axis),
                        };
                        deep = deep.or(push_contact(
                            (&cube, &cube_b),
                            &contact,
                            (tolerances.speculative_distance, size.min(other.size())),
                            flags,
                            Some((&local.basis, flags_b)),
                            feature_hash(cell_a, cell_index(other.dims(), x, y, z), 0),
                            (material_a, *other.material_at(x, y, z)),
                            found,
                        ));
                        if deep.is_some() {
                            return deep;
                        }
                    }
                }
            }
            deep
        }
    }
}

/// The contact of two cubes: the axis of least penetration, its separation and
/// a point halfway between the two surfaces.
struct CubeContact {
    /// Normal from the first cube to the second.
    normal: Vec3,
    /// Signed distance between the surfaces along the normal.
    separation: f32,
    /// Point halfway between the surfaces.
    point: Vec3,
    /// The corners of the patch the cubes overlap in, when they meet face to
    /// face.
    corners: Option<[Vec3; 4]>,
}

/// Returns the point halfway between the surfaces of two cubes along a normal
/// from the first to the second, at the middle of their centres.
fn cube_contact_point(a: &BoxPose, b: &BoxPose, normal: Vec3) -> Vec3 {
    let reach = |cube: &BoxPose| {
        normal.dot(cube.basis.x).abs() * cube.half_extents.x
            + normal.dot(cube.basis.y).abs() * cube.half_extents.y
            + normal.dot(cube.basis.z).abs() * cube.half_extents.z
    };
    (a.center + b.center) * 0.5 + normal * ((reach(a) - reach(b)) * 0.5)
}

/// Appends the point of a cell pair if its normal survives the open faces;
/// the cells' interiors decide, as in [`push_points`], when they sank deep.
fn push_contact(
    cubes: (&BoxPose, &BoxPose),
    contact: &CubeContact,
    (speculative, size): (f32, f32),
    flags_a: u8,
    second: Option<(&Basis, u8)>,
    hash: u32,
    materials: (Material, Material),
    found: &mut Scratch,
) -> Option<(Material, Material)> {
    if contact.separation < -DEEP_OVERLAP_FRACTION * size {
        return Some(materials);
    }
    let Some(normal) = open_normal(contact.normal, flags_a, second) else {
        if let Some((_, flags_b)) = second
            && let Some(open) = open_axis_contact(cubes, contact, flags_a, flags_b, size)
            && open.separation <= speculative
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
        return None;
    };
    match contact
        .corners
        .filter(|_| normal.dot(contact.normal) > 0.9999)
    {
        Some(corners) => {
            for (index, point) in corners.into_iter().enumerate() {
                found.push(FoundPoint {
                    candidate: Candidate {
                        point,
                        separation: contact.separation,
                        feature_id: hash ^ (index as u32 + 1).wrapping_mul(0x9E37_79B1),
                    },
                    normal,
                    materials,
                });
            }
        }
        None => found.push(FoundPoint {
            candidate: Candidate {
                point: contact.point,
                separation: contact.separation * normal.dot(contact.normal),
                feature_id: hash,
            },
            normal,
            materials,
        }),
    }
    None
}

/// The corners of the region where two cubes that meet face to face overlap,
/// halfway between their surfaces, when the contact normal is an axis of the
/// first cube and the second cube is turned about it by almost nothing, so
/// the contact is a patch with the extent of the cells and not a point at its
/// middle. A patch of many cells then has its true corners among its
/// candidates.
fn overlap_corners(a: &BoxPose, b: &BoxPose, normal: Vec3) -> Option<[Vec3; 4]> {
    const ALIGNED: f32 = 0.9998;
    let axes = [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    ];
    let along = axes
        .iter()
        .position(|axis| axis.dot(normal).abs() > ALIGNED)?;
    let b_axes = [b.basis.x, b.basis.y, b.basis.z];
    if !b_axes.iter().any(|axis| axis.dot(normal).abs() > ALIGNED) {
        return None;
    }
    let lateral = [axes[(along + 1) % 3], axes[(along + 2) % 3]];
    let reach = |axis: Vec3| {
        b.half_extents.x * axis.dot(b.basis.x).abs()
            + b.half_extents.y * axis.dot(b.basis.y).abs()
            + b.half_extents.z * axis.dot(b.basis.z).abs()
    };
    let base = cube_contact_point(a, b, normal);
    let mut span = [(0.0_f32, 0.0_f32); 2];
    for (slot, axis) in lateral.iter().enumerate() {
        let low = (a.center.dot(*axis) - a.half_extents.x).max(b.center.dot(*axis) - reach(*axis));
        let high = (a.center.dot(*axis) + a.half_extents.x).min(b.center.dot(*axis) + reach(*axis));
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

/// Finds the contact of two cubes along their open faces alone, for a pair
/// whose axis of least penetration points through a face that touches another
/// solid cell: a corner of one cube that sinks into the flat face of the
/// other. It is kept only when that is not much deeper than the least
/// penetration, which keeps the contacts of cells side by side, whose open
/// faces overlap completely, out.
fn open_axis_contact(
    cubes: (&BoxPose, &BoxPose),
    best: &CubeContact,
    flags_a: u8,
    flags_b: u8,
    size: f32,
) -> Option<CubeContact> {
    let (a, b) = cubes;
    let apart = b.center - a.center;
    let reach = |cube: &BoxPose, axis: Vec3| {
        axis.dot(cube.basis.x).abs() * cube.half_extents.x
            + axis.dot(cube.basis.y).abs() * cube.half_extents.y
            + axis.dot(cube.basis.z).abs() * cube.half_extents.z
    };
    let axes_a = [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    ];
    let axes_b = [b.basis.x, b.basis.y, b.basis.z];
    let mut found: Option<CubeContact> = None;
    for (index, axis) in axes_a.iter().chain(axes_b.iter()).enumerate() {
        let normal = if axis.dot(apart) >= 0.0 {
            *axis
        } else {
            -*axis
        };
        let open_a = {
            let bit = if index < 3 {
                index * 2 + usize::from(normal.dot(*axis) > 0.0)
            } else {
                let local = a.basis.transposed() * normal;
                let (axis_a, value) = [(0, local.x), (1, local.y), (2, local.z)].into_iter().fold(
                    (0, 0.0_f32),
                    |top, item| {
                        if item.1.abs() > top.1.abs() {
                            item
                        } else {
                            top
                        }
                    },
                );
                axis_a * 2 + usize::from(value > 0.0)
            };
            flags_a & (1 << bit) != 0
        };
        let open_b = {
            let local = b.basis.transposed() * -normal;
            let (axis_b, value) = [(0, local.x), (1, local.y), (2, local.z)].into_iter().fold(
                (0, 0.0_f32),
                |top, item| {
                    if item.1.abs() > top.1.abs() {
                        item
                    } else {
                        top
                    }
                },
            );
            flags_b & (1 << (axis_b * 2 + usize::from(value > 0.0))) != 0
        };
        if !open_a || !open_b {
            continue;
        }
        let separation = apart.dot(normal) - reach(a, normal) - reach(b, normal);
        if found.as_ref().is_none_or(|top| separation > top.separation) {
            found = Some(CubeContact {
                normal,
                separation,
                point: cube_contact_point(a, b, normal),
                corners: None,
            });
        }
    }
    found.filter(|open| open.separation - best.separation < MAX_OPEN_AXIS_EXTRA * size)
}

/// How much deeper than the least penetration a contact along open faces may
/// be, in cells.
const MAX_OPEN_AXIS_EXTRA: f32 = 0.25;

/// Appends the points of a cell pair's manifold whose normal survives the
/// open faces, with the normal bent along them.
fn push_points(
    result: &Manifold,
    size: f32,
    flags_a: u8,
    second: Option<(&Basis, u8)>,
    hash: u32,
    materials: (Material, Material),
    found: &mut Scratch,
) -> Option<(Material, Material)> {
    if result.point_count == 0 {
        return None;
    }
    let deepest = result.points[..result.point_count as usize]
        .iter()
        .fold(f32::MAX, |deepest, point| deepest.min(point.separation));
    if deepest < -DEEP_OVERLAP_FRACTION * size {
        return Some(materials);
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

/// Returns the contact points of the two bounding boxes, for shapes whose cells
/// sank deep into each other. Contacts through the open faces cannot say which
/// way to part bodies that overlap that far, since each side's cells push the
/// other way, so the bounding boxes are parted along their shallowest axis.
fn sunk_points(
    first: &VoxelCollision,
    local: &BoxPose,
    tolerances: &Tolerances,
    materials: (Material, Material),
) -> Vec<FoundPoint> {
    let bounds = BoxPose {
        half_extents: first.half_extents(),
        center: Vec3::ZERO,
        basis: Basis::IDENTITY,
    };
    let mut result = Manifold::default();
    collide_boxes(&bounds, local, tolerances, &mut result);
    result.points[..result.point_count as usize]
        .iter()
        .map(|point| FoundPoint {
            candidate: Candidate {
                point: point.point,
                separation: point.separation,
                feature_id: point.feature_id,
            },
            normal: result.normal,
            materials,
        })
        .collect()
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
}

impl Scratch {
    /// Clears the pair while retaining candidate storage.
    fn reset(&mut self, speculative_distance: f32) {
        self.count = 0;
        self.speculative_distance = speculative_distance;
        self.order.clear();
    }

    /// Groups a point by normal and bounds each cluster's candidates while preserving its contact patch.
    fn push(&mut self, point: FoundPoint) {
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
                        materials: point.materials,
                        points: Vec::with_capacity(MAX_CLUSTER_CANDIDATES),
                    });
                }
                let cluster = &mut self.clusters[index];
                cluster.normal = point.normal;
                cluster.deepest = f32::MAX;
                cluster.materials = point.materials;
                cluster.points.clear();
                index
            }
        };
        let cluster = &mut self.clusters[index];
        if point.candidate.separation < cluster.deepest {
            cluster.deepest = point.candidate.separation;
            cluster.normal = point.normal;
            cluster.materials = point.materials;
        }
        if cluster.points.len() == MAX_CLUSTER_CANDIDATES {
            compact_candidates(cluster, self.speculative_distance);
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

/// Reduces a full cluster to patch points and preserves its deepest candidate.
fn compact_candidates(cluster: &mut Cluster, speculative_distance: f32) {
    let deepest = cluster
        .points
        .iter()
        .min_by(|a, b| a.separation.total_cmp(&b.separation))
        .copied();
    let mut manifold = Manifold::default();
    let count = cluster.points.len();
    reduce_candidates(
        &mut cluster.points,
        count,
        cluster.normal,
        speculative_distance,
        &mut manifold,
    );
    cluster.points.clear();
    for point in &manifold.points[..manifold.point_count as usize] {
        cluster.points.push(Candidate {
            point: point.point,
            separation: point.separation,
            feature_id: point.feature_id,
        });
    }
    if let Some(deepest) = deepest
        && !cluster
            .points
            .iter()
            .any(|point| point.feature_id == deepest.feature_id)
    {
        cluster.points.push(deepest);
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

/// Collides a voxel pair using reusable candidate buffers.
pub(crate) fn collide_voxels_with_scratch(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    previous: &[Manifold],
    scratch: &mut Scratch,
) -> Clusters {
    let (pose_a, voxels_a) = first;
    if box_separation(pose_a, second.pose()).distance > tolerances.speculative_distance {
        return Clusters::default();
    }
    let local = relative_pose(pose_a, second.pose());
    let bounds = box_aabb(&local);
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = (bounds.max - bounds.min) * 0.5;
    scratch.reset(tolerances.speculative_distance);
    let separation_cache = match second {
        Collider::Voxels(_, other) => {
            let half_a = voxels_a.size() * 0.5;
            let half_b = other.size() * 0.5;
            Some(SeparationCache::new(
                &BoxPose {
                    half_extents: Vec3::new(half_a, half_a, half_a),
                    basis: Basis::IDENTITY,
                    ..BoxPose::default()
                },
                &BoxPose {
                    half_extents: Vec3::new(half_b, half_b, half_b),
                    basis: local.basis,
                    ..BoxPose::default()
                },
            ))
        }
        Collider::Box(_, _) => None,
    };
    let mut deep = None;
    if let Some((low, high)) = cell_range(voxels_a, center, radius, tolerances.speculative_distance)
    {
        'cells: for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in voxels_a.surface_range(y, z, low[0], high[0]) {
                    let flags = voxels_a.flags_at(x, y, z);
                    if flags & SOLID == 0 || flags & OPEN_FACES == 0 {
                        continue;
                    }
                    deep = deep.or(collide_cell(
                        voxels_a,
                        [x, y, z],
                        flags,
                        second,
                        &local,
                        tolerances,
                        separation_cache.as_ref(),
                        scratch,
                    ));
                    if deep.is_some() {
                        break 'cells;
                    }
                }
            }
        }
    }
    if let Some(materials) = deep {
        scratch.reset(tolerances.speculative_distance);
        for point in sunk_points(voxels_a, &local, tolerances, materials) {
            scratch.push(point);
        }
    }
    let mut result = Clusters::default();
    scratch.order_clusters();
    for &index in &scratch.order {
        let cluster = &mut scratch.clusters[index];
        let slot = result.count;
        let manifold = &mut result.manifolds[slot];
        let normal = pose_a.basis * cluster.normal;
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

/// Tells whether any solid cell of `first` sinks into `second` by more than
/// `depth`, stopping at the first that does. Closed faces are not considered:
/// cells that touch have no depth.
pub fn sinks_into(
    first: (&BoxPose, &VoxelCollision),
    second: &Collider<'_>,
    tolerances: &Tolerances,
    depth: f32,
) -> bool {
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
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            for x in voxels_a.surface_range(y, z, low[0], high[0]) {
                let flags = voxels_a.flags_at(x, y, z);
                if flags & SOLID == 0 || flags & OPEN_FACES == 0 {
                    continue;
                }
                let cube = BoxPose {
                    half_extents: Vec3::new(half, half, half),
                    center: voxels_a.cell_center(x, y, z),
                    basis: Basis::IDENTITY,
                };
                if cell_sinks(&cube, second, &local, tolerances, depth) {
                    return true;
                }
            }
        }
    }
    false
}

/// Tells whether a cube sinks into a collider by more than `depth`.
fn cell_sinks(
    cube: &BoxPose,
    second: &Collider<'_>,
    local: &BoxPose,
    tolerances: &Tolerances,
    depth: f32,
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
                        let cube_b = BoxPose {
                            half_extents: Vec3::new(half_b, half_b, half_b),
                            center,
                            basis: local.basis,
                        };
                        if box_separation(cube, &cube_b).distance < depth {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }
}
