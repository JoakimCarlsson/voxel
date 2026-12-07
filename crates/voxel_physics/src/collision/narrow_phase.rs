//! Box-box narrowphase: separating axis test on 15 axes, face clipping,
//! edge contacts, manifold reduction and feature ids.

use crate::collision::manifold;
use crate::shape::Cuboid;
use voxel_math::{Aabb, Basis, Transform, Vec3, select_clamp, select_max};

use crate::collision::Manifold;

/// Feature id flag set when the reference face belongs to box b.
const REFERENCE_B_FLAG: u32 = 0x8000_0000;

/// Feature id flag set for edge-edge contacts.
const EDGE_CONTACT_FLAG: u32 = 0x4000_0000;

/// Edge cross products shorter than this are treated as parallel edges.
const PARALLEL_EDGE_TOLERANCE: f32 = 0.005;

/// Candidate scores are scaled by this before they are compared, which keeps
/// the earlier candidate on near ties.
const REDUCTION_BIAS: f32 = 0.95;

/// Perpendicular fallback switches axes when the normal's x exceeds this.
const PERPENDICULAR_SWITCH: f32 = 0.57735;

/// Below this the edge closest-point solve treats the edges as parallel.
const CLOSEST_POINT_PARALLEL: f32 = 1e-6;

/// Capacity of the clip polygon and candidate buffers.
const CLIP_CAPACITY: usize = 16;

/// An oriented box in world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxPose {
    /// Half size along each local axis.
    pub half_extents: Vec3,
    /// World centre.
    pub center: Vec3,
    /// World orientation; the columns are the box axes.
    pub basis: Basis,
}

/// Distances that decide when the narrowphase keeps a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerances {
    /// Separation up to which a speculative point is kept.
    pub speculative_distance: f32,
    /// Allowed penetration.
    pub linear_slop: f32,
}

impl Default for Tolerances {
    /// Returns a speculative distance of 0.02 and a linear slop of 0.005.
    fn default() -> Self {
        Self {
            speculative_distance: 0.02,
            linear_slop: 0.005,
        }
    }
}

/// The axis of greatest separation between two boxes and that separation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxSeparation {
    /// Axis pointing from the first box to the second.
    pub axis: Vec3,
    /// Signed distance along the axis, negative when overlapping.
    pub distance: f32,
}

/// A vertex of a clipped face polygon with the ids that name its feature.
#[derive(Clone, Copy, Debug, Default)]
struct ClipVertex {
    /// World position.
    point: Vec3,
    /// Feature id of the vertex.
    id: u32,
    /// Edge the vertex lies on, or the clip plane that last cut it.
    edge: u32,
}

/// A contact point before manifold reduction.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Candidate {
    /// World position.
    pub(super) point: Vec3,
    /// Signed distance along the normal.
    pub(super) separation: f32,
    /// Feature id of the point.
    pub(super) feature_id: u32,
}

/// Fixed-capacity polygon used by the clipper.
type ClipPolygon = [ClipVertex; CLIP_CAPACITY];

/// A clip plane `dot(normal, p) = offset` with the index that tags the
/// vertices it creates.
#[derive(Clone, Copy, Debug)]
struct ClipPlane {
    /// Plane normal; points outside the face are positive.
    normal: Vec3,
    /// Plane offset along the normal.
    offset: f32,
    /// Index of the plane, zero to three.
    index: u32,
}

/// The reference face a clip works against.
#[derive(Clone, Copy, Debug)]
struct ReferenceFace<'a> {
    /// Box that owns the reference face.
    reference: &'a BoxPose,
    /// Box whose incident face is clipped.
    incident: &'a BoxPose,
    /// Local axis of the face normal.
    axis: i32,
    /// Whether the face is on the positive side of the axis.
    positive: bool,
    /// Feature id flag identifying which box is the reference.
    flag: u32,
}

/// A support edge of a box along a local axis.
#[derive(Clone, Copy, Debug, Default)]
struct EdgeSegment {
    /// Midpoint of the edge.
    center: Vec3,
    /// Unit direction of the edge.
    direction: Vec3,
    /// Half the edge length.
    half_length: f32,
}

/// Builds the world pose of a body-space shape on a body with transform `body`.
pub fn world_pose(body: &Transform, shape: &Cuboid) -> BoxPose {
    BoxPose {
        half_extents: shape.half_extents,
        center: body.transform_point(shape.transform.origin),
        basis: body.basis * shape.transform.basis,
    }
}

/// Returns the basis axis with the given index; any index above one gives z,
///.
fn axis_of(basis: &Basis, index: i32) -> Vec3 {
    match index {
        0 => basis.x,
        1 => basis.y,
        _ => basis.z,
    }
}

/// Returns the extent with the given index; any index above one gives z.
fn extent_of(half_extents: Vec3, index: i32) -> f32 {
    match index {
        0 => half_extents.x,
        1 => half_extents.y,
        _ => half_extents.z,
    }
}

/// Returns the sign multiplier of a face side, 1 for positive and -1 otherwise.
fn side_sign(positive: bool) -> f32 {
    if positive { 1.0 } else { -1.0 }
}

/// Returns the radius of a box projected onto a unit axis.
fn projected_radius(boxed: &BoxPose, n: Vec3) -> f32 {
    n.dot(boxed.basis.x).abs() * boxed.half_extents.x
        + n.dot(boxed.basis.y).abs() * boxed.half_extents.y
        + n.dot(boxed.basis.z).abs() * boxed.half_extents.z
}

/// Returns the gap between two boxes along a unit axis, negative when their
/// projections overlap.
fn separation_along(a: &BoxPose, b: &BoxPose, n: Vec3) -> f32 {
    (b.center - a.center).dot(n).abs() - projected_radius(a, n) - projected_radius(b, n)
}

/// Returns a unit vector perpendicular to `n`.
pub(super) fn perpendicular(n: Vec3) -> Vec3 {
    if n.x.abs() > PERPENDICULAR_SWITCH {
        return Vec3::new(n.y, -n.x, 0.0).normalize();
    }
    Vec3::new(0.0, n.z, -n.y).normalize()
}

/// Returns the box axis with the given index among the six face axes, a then b.
fn face_axis(a: &BoxPose, b: &BoxPose, index: i32) -> Vec3 {
    if index < 3 {
        axis_of(&a.basis, index)
    } else {
        axis_of(&b.basis, index - 3)
    }
}

/// Returns `n` flipped when needed so it points along `d`.
fn oriented_along(n: Vec3, d: Vec3) -> Vec3 {
    if n.dot(d) >= 0.0 { n } else { -n }
}

/// Returns the normalised cross product of two edge axes, or nothing when the
/// edges are nearly parallel.
fn edge_axis(a: &BoxPose, b: &BoxPose, i: i32, j: i32) -> Option<Vec3> {
    let n = axis_of(&a.basis, i).cross(axis_of(&b.basis, j));
    let length_sq = n.dot(n);
    if length_sq < PARALLEL_EDGE_TOLERANCE * PARALLEL_EDGE_TOLERANCE {
        return None;
    }
    Some(n / length_sq.sqrt())
}

/// Builds the id of a face vertex from the side bits of its three axes.
fn vertex_id(
    face: i32,
    positive: bool,
    u_axis: i32,
    u_positive: bool,
    v_axis: i32,
    v_positive: bool,
) -> u32 {
    let mut id = 0_u32;
    if positive {
        id |= 1_u32 << face;
    }
    if u_positive {
        id |= 1_u32 << u_axis;
    }
    if v_positive {
        id |= 1_u32 << v_axis;
    }
    id
}

/// Writes the face of `boxed` most anti-parallel to `reference_normal` into
/// `polygon` as four vertices and returns the count.
fn incident_face(boxed: &BoxPose, reference_normal: Vec3, polygon: &mut ClipPolygon) -> usize {
    let mut best_axis = 0_i32;
    let mut best = f32::MAX;
    let mut positive = false;
    for axis in 0..3 {
        let d = axis_of(&boxed.basis, axis).dot(reference_normal);
        if d < best {
            best = d;
            best_axis = axis;
            positive = true;
        }
        if -d < best {
            best = -d;
            best_axis = axis;
            positive = false;
        }
    }
    let u_axis = (best_axis + 1) % 3;
    let v_axis = (best_axis + 2) % 3;
    let n = axis_of(&boxed.basis, best_axis) * side_sign(positive);
    let u = axis_of(&boxed.basis, u_axis);
    let v = axis_of(&boxed.basis, v_axis);
    let hn = extent_of(boxed.half_extents, best_axis);
    let hu = extent_of(boxed.half_extents, u_axis);
    let hv = extent_of(boxed.half_extents, v_axis);
    let face_center = boxed.center + n * hn;

    let corners: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    for (i, &(su, sv)) in corners.iter().enumerate() {
        polygon[i].point = face_center + u * (su * hu) + v * (sv * hv);
        polygon[i].id = vertex_id(best_axis, positive, u_axis, su > 0.0, v_axis, sv > 0.0);
        polygon[i].edge = i as u32;
    }
    4
}

/// Clips the first `count` vertices of `input` against a plane, keeping the
/// part with `dot(normal, p) <= offset`, writes the result to `output` and
/// returns its vertex count. Vertices beyond the buffer capacity are dropped.
fn clip_polygon(
    input: &ClipPolygon,
    count: usize,
    plane: &ClipPlane,
    output: &mut ClipPolygon,
) -> usize {
    let plane_index = plane.index;
    let mut out = 0_usize;
    for i in 0..count {
        let current = &input[i];
        let next = &input[(i + 1) % count];
        let d_current = current.point.dot(plane.normal) - plane.offset;
        let d_next = next.point.dot(plane.normal) - plane.offset;
        if d_current <= 0.0 && out < output.len() {
            output[out] = *current;
            out += 1;
        }
        if (d_current < 0.0 && d_next > 0.0) || (d_current > 0.0 && d_next < 0.0) {
            let t = d_current / (d_current - d_next);
            let mut vertex = ClipVertex {
                point: current.point + (next.point - current.point) * t,
                ..ClipVertex::default()
            };
            let leaving = d_current < 0.0;
            vertex.id = if current.edge < 4 {
                8 + current.edge * 4 + plane_index
            } else {
                24 + (current.edge - 4) * 4 + plane_index
            };
            vertex.edge = if leaving {
                4 + plane_index
            } else {
                current.edge
            };
            if out < output.len() {
                output[out] = vertex;
                out += 1;
            }
        }
    }
    out
}

/// Clips the incident face against the four side planes of the reference face
/// and keeps the points closer than `speculative_distance`, writing them to
/// `candidates`. Returns the candidate count and the reference face normal.
fn face_candidates(
    face: &ReferenceFace<'_>,
    speculative_distance: f32,
    candidates: &mut [Candidate; CLIP_CAPACITY],
) -> (usize, Vec3) {
    let reference = face.reference;
    let incident = face.incident;
    let reference_axis = face.axis;
    let reference_positive = face.positive;
    let flag = face.flag;
    let reference_normal =
        axis_of(&reference.basis, reference_axis) * side_sign(reference_positive);
    let u_axis = (reference_axis + 1) % 3;
    let v_axis = (reference_axis + 2) % 3;
    let u = axis_of(&reference.basis, u_axis);
    let v = axis_of(&reference.basis, v_axis);
    let hn = extent_of(reference.half_extents, reference_axis);
    let hu = extent_of(reference.half_extents, u_axis);
    let hv = extent_of(reference.half_extents, v_axis);

    let mut buffer_a = [ClipVertex::default(); CLIP_CAPACITY];
    let mut buffer_b = [ClipVertex::default(); CLIP_CAPACITY];
    let mut count = incident_face(incident, reference_normal, &mut buffer_a);
    let cu = reference.center.dot(u);
    let cv = reference.center.dot(v);
    let plane = |normal, offset, index| ClipPlane {
        normal,
        offset,
        index,
    };
    count = clip_polygon(&buffer_a, count, &plane(u, cu + hu, 0), &mut buffer_b);
    count = clip_polygon(&buffer_b, count, &plane(-u, -cu + hu, 1), &mut buffer_a);
    count = clip_polygon(&buffer_a, count, &plane(v, cv + hv, 2), &mut buffer_b);
    count = clip_polygon(&buffer_b, count, &plane(-v, -cv + hv, 3), &mut buffer_a);

    let face_offset = reference.center.dot(reference_normal) + hn;
    let face_bits = ((reference_axis * 2 + i32::from(!reference_positive)) as u32) << 16;
    let mut out = 0_usize;
    for vertex in &buffer_a[..count] {
        let separation = vertex.point.dot(reference_normal) - face_offset;
        if separation >= speculative_distance {
            continue;
        }
        let candidate = &mut candidates[out];
        out += 1;
        candidate.point = vertex.point - reference_normal * (0.5 * separation);
        candidate.separation = separation;
        candidate.feature_id = flag | face_bits | vertex.id;
    }
    (out, reference_normal)
}

/// Appends a candidate to a manifold as its next point.
fn emit_candidate(manifold: &mut Manifold, candidate: &Candidate) {
    let point = &mut manifold.points[manifold.point_count as usize];
    manifold.point_count += 1;
    point.point = candidate.point;
    point.separation = candidate.separation;
    point.feature_id = candidate.feature_id;
}

/// Removes the candidate at `index` by moving the last one into its place and
/// returns it.
fn take_candidate(candidates: &mut [Candidate], count: &mut usize, index: usize) -> Candidate {
    let chosen = candidates[index];
    candidates[index] = candidates[*count - 1];
    *count -= 1;
    chosen
}

/// Reduces candidates to at most four manifold points: the extreme
/// point along a perpendicular, the point farthest from it, the point that
/// maximises the triangle area and the point farthest outside that triangle.
pub(super) fn reduce_candidates(
    candidates: &mut [Candidate],
    count: usize,
    normal: Vec3,
    speculative_distance: f32,
    manifold: &mut Manifold,
) {
    let mut count = count;
    if count <= manifold::MAX_POINTS as usize {
        for candidate in &candidates[..count] {
            emit_candidate(manifold, candidate);
        }
        return;
    }

    let perp = perpendicular(normal);
    let mut best_index = 0_usize;
    let mut best_score = -f32::MAX;
    for (i, candidate) in candidates[..count].iter().enumerate() {
        let score = -candidate.separation + perp.dot(candidate.point);
        if REDUCTION_BIAS * score > best_score {
            best_score = score;
            best_index = i;
        }
    }
    let a = take_candidate(candidates, &mut count, best_index);

    best_index = 0;
    best_score = -f32::MAX;
    for (i, candidate) in candidates[..count].iter().enumerate() {
        let d = candidate.point - a.point;
        let tangential = d - normal * d.dot(normal);
        let depth = select_max(0.0, -candidate.separation);
        let score = tangential.dot(tangential) + 4.0 * depth * depth;
        if REDUCTION_BIAS * score > best_score {
            best_score = score;
            best_index = i;
        }
    }
    let b = take_candidate(candidates, &mut count, best_index);

    let tolerance_sq = speculative_distance * speculative_distance;
    best_index = count;
    best_score = tolerance_sq;
    for (i, candidate) in candidates[..count].iter().enumerate() {
        let area = (b.point - a.point).cross(candidate.point - a.point);
        let score = area.dot(normal).abs();
        if REDUCTION_BIAS * score > best_score {
            best_score = score;
            best_index = i;
        }
    }
    if best_index == count {
        emit_candidate(manifold, &a);
        emit_candidate(manifold, &b);
        return;
    }
    let c = take_candidate(candidates, &mut count, best_index);
    let orientation = if (b.point - a.point).cross(c.point - a.point).dot(normal) >= 0.0 {
        1.0_f32
    } else {
        -1.0_f32
    };

    best_index = count;
    best_score = tolerance_sq;
    for (i, candidate) in candidates[..count].iter().enumerate() {
        let p = candidate.point;
        let area_ab = -orientation * (b.point - a.point).cross(p - a.point).dot(normal);
        let area_bc = -orientation * (c.point - b.point).cross(p - b.point).dot(normal);
        let area_ca = -orientation * (a.point - c.point).cross(p - c.point).dot(normal);
        let score = select_max(select_max(area_ab, area_bc), area_ca);
        if REDUCTION_BIAS * score > best_score {
            best_score = score;
            best_index = i;
        }
    }
    emit_candidate(manifold, &a);
    emit_candidate(manifold, &b);
    emit_candidate(manifold, &c);
    if best_index < count {
        emit_candidate(manifold, &candidates[best_index]);
    }
}

/// Returns the edge of a box along `axis` that lies farthest in `direction`.
fn support_edge(boxed: &BoxPose, axis: i32, direction: Vec3) -> EdgeSegment {
    let mut edge = EdgeSegment {
        center: boxed.center,
        ..EdgeSegment::default()
    };
    for k in 0..3 {
        if k == axis {
            continue;
        }
        let a = axis_of(&boxed.basis, k);
        let sign = side_sign(a.dot(direction) >= 0.0);
        edge.center += a * (sign * extent_of(boxed.half_extents, k));
    }
    edge.direction = axis_of(&boxed.basis, axis);
    edge.half_length = extent_of(boxed.half_extents, axis);
    edge
}

/// Finds the closest points of two segments, one on each, by clamping the
/// unconstrained solution.
fn closest_points(a: &EdgeSegment, b: &EdgeSegment) -> (Vec3, Vec3) {
    let r = a.center - b.center;
    let dd = a.direction.dot(b.direction);
    let ra = a.direction.dot(r);
    let rb = b.direction.dot(r);
    let denominator = 1.0 - dd * dd;
    let mut s = 0.0_f32;
    if denominator > CLOSEST_POINT_PARALLEL {
        s = select_clamp((dd * rb - ra) / denominator, -a.half_length, a.half_length);
    }
    let t = select_clamp(dd * s + rb, -b.half_length, b.half_length);
    s = select_clamp(dd * t - ra, -a.half_length, a.half_length);
    (a.center + a.direction * s, b.center + b.direction * t)
}

/// Copies the accumulated normal impulse from points of the previous manifold
/// with the same feature id.
pub(super) fn warm_start(previous: &Manifold, manifold: &mut Manifold) {
    for point in &mut manifold.points[..manifold.point_count as usize] {
        for old in &previous.points[..previous.point_count as usize] {
            if old.feature_id == point.feature_id {
                point.normal_impulse = old.normal_impulse;
                point.persisted = true;
                break;
            }
        }
    }
}

/// Returns the world bounds of an oriented box.
pub fn box_aabb(boxed: &BoxPose) -> Aabb {
    let extent = boxed.basis.x.abs() * boxed.half_extents.x
        + boxed.basis.y.abs() * boxed.half_extents.y
        + boxed.basis.z.abs() * boxed.half_extents.z;
    Aabb::new(boxed.center - extent, boxed.center + extent)
}

/// Finds the axis of greatest separation among the 15 candidate axes: the six
/// face axes first, then the nine edge crosses that are not nearly parallel.
/// The first axis with the largest distance wins.
pub fn box_separation(a: &BoxPose, b: &BoxPose) -> BoxSeparation {
    let d = b.center - a.center;
    let mut best = BoxSeparation {
        distance: -f32::MAX,
        ..BoxSeparation::default()
    };
    for i in 0..6 {
        let n = face_axis(a, b, i);
        let s = separation_along(a, b, n);
        if s > best.distance {
            best.distance = s;
            best.axis = oriented_along(n, d);
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            let Some(n) = edge_axis(a, b, i, j) else {
                continue;
            };
            let s = separation_along(a, b, n);
            if s > best.distance {
                best.distance = s;
                best.axis = oriented_along(n, d);
            }
        }
    }
    best
}

/// Tells whether two boxes are parted by more than `limit` along one of the
/// 15 candidate axes, which is whether the distance of [`box_separation`]
/// exceeds `limit`, stopping at the first axis that parts them so.
pub fn boxes_parted_beyond(a: &BoxPose, b: &BoxPose, limit: f32) -> bool {
    for i in 0..6 {
        if separation_along(a, b, face_axis(a, b, i)) > limit {
            return true;
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            if edge_axis(a, b, i, j).is_some_and(|n| separation_along(a, b, n) > limit) {
                return true;
            }
        }
    }
    false
}

/// Tells whether two boxes stay parted by more than `limit` while the first
/// moves by `travel` relative to the second: along the axis that parted
/// them last time, `hint` when it is a unit vector, or one of the six face
/// axes of the boxes, their gap less the part of the travel along it exceeds
/// `limit`. The edge axes are left out: boxes parted only along one of them
/// are rare, and the answer may be no where yes was right, never the other
/// way.
pub fn boxes_swept_apart(
    a: &BoxPose,
    b: &BoxPose,
    (travel, hint): (Vec3, Vec3),
    limit: f32,
) -> bool {
    let parted = |n: Vec3| separation_along(a, b, n) - travel.dot(n).abs() > limit;
    if hint.dot(hint) > 0.5 && parted(hint) {
        return true;
    }
    for i in 0..6 {
        if parted(face_axis(a, b, i)) {
            return true;
        }
    }
    false
}

/// Separating axes and projected radii shared by boxes with fixed extents and orientations.
#[derive(Clone, Debug)]
pub(super) struct SeparationCache {
    /// Face axes followed by nonparallel edge axes.
    axes: [Vec3; 15],
    /// Projected radius of the first box along each axis.
    radius_a: [f32; 15],
    /// Projected radius of the second box along each axis.
    radius_b: [f32; 15],
    /// Sum of the two projected radii along each axis.
    radius_sum: [f32; 15],
    /// Number of live axes.
    count: usize,
}

impl SeparationCache {
    /// Prepares the same axes and radii as the box separation search.
    pub(super) fn new(a: &BoxPose, b: &BoxPose) -> Self {
        let mut cache = Self {
            axes: [Vec3::ZERO; 15],
            radius_a: [0.0; 15],
            radius_b: [0.0; 15],
            radius_sum: [0.0; 15],
            count: 0,
        };
        for i in 0..6 {
            cache.add_axis(a, b, face_axis(a, b, i));
        }
        for i in 0..3 {
            for j in 0..3 {
                if let Some(axis) = edge_axis(a, b, i, j) {
                    cache.add_axis(a, b, axis);
                }
            }
        }
        cache
    }

    /// Appends an axis and the two projected radii.
    fn add_axis(&mut self, a: &BoxPose, b: &BoxPose, axis: Vec3) {
        let index = self.count;
        self.axes[index] = axis;
        self.radius_a[index] = projected_radius(a, axis);
        self.radius_b[index] = projected_radius(b, axis);
        self.radius_sum[index] = self.radius_a[index] + self.radius_b[index];
        self.count += 1;
    }

    /// Finds the index of the axis of greatest separation for a displacement
    /// and that separation; the first axis with the largest distance wins.
    /// Nothing when the separation exceeds `limit`: the search stops at the
    /// first axis that parts the boxes by more, which most pairs of cells
    /// that are not in contact have among their first.
    pub(super) fn best_within(&self, displacement: Vec3, limit: f32) -> Option<(usize, f32)> {
        let mut best = (0, -f32::MAX);
        for index in 0..self.count {
            let distance = displacement.dot(self.axes[index]).abs() - self.radius_sum[index];
            if distance > limit {
                return None;
            }
            if distance > best.1 {
                best = (index, distance);
            }
        }
        Some(best)
    }

    /// Returns the number of axes.
    pub(super) const fn count(&self) -> usize {
        self.count
    }

    /// Returns an axis as it was prepared.
    pub(super) const fn axis(&self, index: usize) -> Vec3 {
        self.axes[index]
    }

    /// Returns an axis flipped when needed so that it points along a
    /// displacement, and whether it was left as prepared.
    pub(super) fn oriented(&self, index: usize, displacement: Vec3) -> (Vec3, bool) {
        let axis = self.axes[index];
        if axis.dot(displacement) >= 0.0 {
            (axis, true)
        } else {
            (-axis, false)
        }
    }

    /// Returns the projected radii of the two boxes along an axis.
    pub(super) const fn radii(&self, index: usize) -> (f32, f32) {
        (self.radius_a[index], self.radius_b[index])
    }

    /// Tells whether the greatest separation for a displacement is below
    /// `depth`, stopping at the first axis that says otherwise.
    pub(super) fn closer_than(&self, displacement: Vec3, depth: f32) -> bool {
        for index in 0..self.count {
            let distance = displacement.dot(self.axes[index]).abs() - self.radius_sum[index];
            if distance >= depth {
                return false;
            }
        }
        true
    }
}

/// Records a separating axis as the manifold normal and axis.
fn separate(manifold: &mut Manifold, axis: Vec3) {
    manifold.separating_axis = axis;
    manifold.normal = axis;
}

/// The best edge pair found by the edge axis search.
struct BestEdge {
    /// Local axis index on box a.
    a: i32,
    /// Local axis index on box b.
    b: i32,
    /// Axis pointing from a to b.
    axis: Vec3,
    /// Separation along the axis.
    separation: f32,
}

/// Builds the single edge-edge contact point of a manifold.
fn edge_contact(a: &BoxPose, b: &BoxPose, edge: &BestEdge, manifold: &mut Manifold) -> Vec3 {
    let normal = edge.axis;
    let edge_a = support_edge(a, edge.a, normal);
    let edge_b = support_edge(b, edge.b, -normal);
    let (pa, pb) = closest_points(&edge_a, &edge_b);
    let point = &mut manifold.points[0];
    point.point = (pa + pb) * 0.5;
    point.separation = (pb - pa).dot(normal);
    point.feature_id = EDGE_CONTACT_FLAG | ((edge.a as u32) << 8) | edge.b as u32;
    manifold.point_count = 1;
    normal
}

/// Builds the face contact points of a manifold from the best face axis and
/// returns the manifold normal and the number of points that survived
/// clipping.
fn face_contact(
    a: &BoxPose,
    b: &BoxPose,
    best_face: i32,
    d: Vec3,
    speculative: f32,
    manifold: &mut Manifold,
) -> (Vec3, usize) {
    let mut candidates = [Candidate::default(); CLIP_CAPACITY];
    let (count, normal) = if best_face < 3 {
        let positive = axis_of(&a.basis, best_face).dot(d) >= 0.0;
        let face = ReferenceFace {
            reference: a,
            incident: b,
            axis: best_face,
            positive,
            flag: 0,
        };
        face_candidates(&face, speculative, &mut candidates)
    } else {
        let axis = best_face - 3;
        let positive = axis_of(&b.basis, axis).dot(d) <= 0.0;
        let face = ReferenceFace {
            reference: b,
            incident: a,
            axis,
            positive,
            flag: REFERENCE_B_FLAG,
        };
        let (count, reference_normal) = face_candidates(&face, speculative, &mut candidates);
        (count, -reference_normal)
    };
    if count > 0 {
        reduce_candidates(&mut candidates, count, normal, speculative, manifold);
    }
    (normal, count)
}

/// Tells whether two boxes are farther apart than the speculative distance,
/// and returns a unit axis along which they are.
///
/// `hint`, the axis an earlier call returned for the pair, is tested first, so
/// boxes that stay apart cost one projection rather than the full separating
/// axis test; a zero hint is skipped.
pub fn boxes_apart(a: &BoxPose, b: &BoxPose, hint: Vec3, tolerances: &Tolerances) -> Option<Vec3> {
    let speculative = tolerances.speculative_distance;
    if hint.dot(hint) > 0.5 && separation_along(a, b, hint) > speculative {
        return Some(hint);
    }
    let separation = box_separation(a, b);
    (separation.distance > speculative).then_some(separation.axis)
}

/// Builds the contact manifold of two boxes, updating `manifold` in place.
///
/// The previous contents seed the search: its separating axis is tested first
/// and its points donate accumulated impulses to points with the same feature
/// id. When the boxes are separated by more than the speculative distance the
/// manifold ends with no points and the separating axis as its normal. An edge
/// contact replaces the face contact when the best edge axis beats the best
/// face axis by more than the linear slop.
pub fn collide_boxes(a: &BoxPose, b: &BoxPose, tolerances: &Tolerances, manifold: &mut Manifold) {
    let previous = *manifold;
    manifold.point_count = 0;
    for point in &mut manifold.points {
        *point = manifold::Point::default();
    }
    let speculative = tolerances.speculative_distance;

    if previous.separating_axis.dot(previous.separating_axis) > 0.5
        && separation_along(a, b, previous.separating_axis) > speculative
    {
        manifold.normal = previous.separating_axis;
        return;
    }

    let d = b.center - a.center;
    let mut best_face = -1_i32;
    let mut best_face_separation = -f32::MAX;
    for i in 0..6 {
        let n = face_axis(a, b, i);
        let s = separation_along(a, b, n);
        if s > speculative {
            separate(manifold, n);
            return;
        }
        if s > best_face_separation {
            best_face_separation = s;
            best_face = i;
        }
    }

    let mut best_edge = BestEdge {
        a: -1,
        b: -1,
        axis: Vec3::ZERO,
        separation: -f32::MAX,
    };
    for i in 0..3 {
        for j in 0..3 {
            let Some(n) = edge_axis(a, b, i, j) else {
                continue;
            };
            let s = separation_along(a, b, n);
            if s > speculative {
                separate(manifold, n);
                return;
            }
            if s > best_edge.separation {
                best_edge = BestEdge {
                    a: i,
                    b: j,
                    axis: oriented_along(n, d),
                    separation: s,
                };
            }
        }
    }

    let normal = if best_edge.a >= 0
        && best_edge.separation > best_face_separation + tolerances.linear_slop
    {
        edge_contact(a, b, &best_edge, manifold)
    } else {
        let (normal, count) = face_contact(a, b, best_face, d, speculative, manifold);
        if count == 0 {
            separate(manifold, normal);
            return;
        }
        normal
    };

    manifold.normal = normal;
    manifold.separating_axis = normal;
    warm_start(&previous, manifold);
}
