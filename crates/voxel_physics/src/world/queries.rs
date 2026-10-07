//! Spatial queries: ray casts, shape casts and overlap tests against the
//! shapes of the world.

use crate::body::RigidHandle;
use crate::body::StaticHandle;
use crate::collision::ray_cast;
use crate::collision::shape_cast;
use crate::collision::voxel_cast;
use crate::collision::voxel_narrow;
use crate::material::Material;
use crate::shape;
use crate::world;
use voxel_math::{Basis, Vec3, select_min};

use crate::collision::{BoxPose, Manifold, box_aabb, collide_boxes};

/// Most candidate shapes a shape overlap query keeps, the lowest-ordered.
const MAX_OVERLAP_CANDIDATES: usize = 64;

/// Tells whether every component of a vector is finite.
fn is_finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Tells whether every axis of a basis is finite.
fn is_finite_basis(basis: &Basis) -> bool {
    is_finite(basis.x) && is_finite(basis.y) && is_finite(basis.z)
}

/// Tells whether query half extents are finite and at least the minimum box
/// size.
fn valid_query_extents(half_extents: Vec3) -> bool {
    is_finite(half_extents)
        && half_extents.x >= shape::MIN_HALF_EXTENT
        && half_extents.y >= shape::MIN_HALF_EXTENT
        && half_extents.z >= shape::MIN_HALF_EXTENT
}

/// Tells whether a shape belongs to an excluded body.
fn excluded(reference: &shape::Ref, rigid: RigidHandle, fixed: StaticHandle) -> bool {
    (rigid.valid() && reference.rigid == rigid) || (fixed.valid() && reference.fixed == fixed)
}

/// Tells whether a candidate hit beats the closest so far: nearer, or equal
/// with a lower packed shape order.
fn beats_closest(
    fraction: f32,
    closest_fraction: f32,
    reference: &shape::Ref,
    closest: Option<&shape::Ref>,
) -> bool {
    let Some(closest_ref) = closest else {
        return true;
    };
    fraction < closest_fraction
        || (fraction == closest_fraction && shape::pack(*reference) < shape::pack(*closest_ref))
}

impl world::World {
    /// Finds the nearest shape hit by a ray; equal fractions resolve by
    /// packed shape order. Returns nothing for a non-finite origin or
    /// translation or a zero-length translation.
    pub fn ray_cast(&mut self, query: &ray_cast::Query) -> Option<ray_cast::Hit> {
        let valid_translation =
            is_finite(query.translation) && query.translation.dot(query.translation) > 0.0;
        if !is_finite(query.origin) || !valid_translation {
            return None;
        }
        self.prepare_queries();
        self.nearest_ray_hit(query)
    }

    /// Finds the nearest shape hit by a ray in the prepared world.
    fn nearest_ray_hit(&self, query: &ray_cast::Query) -> Option<ray_cast::Hit> {
        let shapes = self.shapes();
        let mut closest: Option<ray_cast::Hit> = None;
        let mut closest_ref = shape::Ref::default();
        let mut closest_fraction = 1.0_f32;
        self.broad_phase.ray_cast(
            query.origin,
            query.translation,
            closest_fraction,
            |reference, _| {
                let pose = shapes.pose_of(*reference);
                let candidate = match &shapes.shape_of(*reference).voxels {
                    Some(voxels) => voxel_cast::ray_voxels(query, &pose, voxels, closest_fraction),
                    None => ray_cast::against_box(query, &pose, closest_fraction),
                };
                if !candidate.hit {
                    return closest_fraction;
                }
                let closest_shape = closest.as_ref().map(|_| &closest_ref);
                if beats_closest(
                    candidate.fraction,
                    closest_fraction,
                    reference,
                    closest_shape,
                ) {
                    closest_fraction = candidate.fraction;
                    closest_ref = *reference;
                    closest = Some(ray_cast::Hit {
                        rigid_body: reference.rigid,
                        static_body: reference.fixed,
                        shape: reference.shape,
                        position: candidate.position,
                        normal: candidate.normal,
                        fraction: candidate.fraction,
                    });
                }
                closest_fraction
            },
        );
        closest
    }

    /// Sweeps a box and finds the first shape it hits; equal fractions
    /// resolve by packed shape order. Returns nothing for a non-finite pose,
    /// a non-finite or zero translation, a non-positive or non-finite maximum
    /// fraction, or half extents below the minimum box size. The maximum
    /// fraction is clamped to one.
    pub fn shape_cast(&mut self, query: &shape_cast::Query) -> Option<shape_cast::Hit> {
        let valid_from = is_finite(query.from.origin) && is_finite_basis(&query.from.basis);
        let valid_translation =
            is_finite(query.translation) && query.translation.dot(query.translation) > 0.0;
        let valid_fraction = query.max_fraction.is_finite() && query.max_fraction > 0.0;
        if !valid_from
            || !valid_translation
            || !valid_fraction
            || !valid_query_extents(query.half_extents)
        {
            return None;
        }
        let mut clamped = *query;
        clamped.max_fraction = select_min(query.max_fraction, 1.0);
        self.prepare_queries();
        self.nearest_shape_cast_hit(&clamped)
    }

    /// Finds the first shape a swept box hits in the prepared world.
    fn nearest_shape_cast_hit(&self, query: &shape_cast::Query) -> Option<shape_cast::Hit> {
        let tolerances = self.tolerances();
        let shapes = self.shapes();
        let moving = BoxPose {
            half_extents: query.half_extents,
            center: query.from.origin,
            basis: query.from.basis,
        };
        let swept_end = BoxPose {
            half_extents: query.half_extents,
            center: query.from.origin + query.translation,
            basis: query.from.basis,
        };
        let bounds = box_aabb(&moving)
            .merge(&box_aabb(&swept_end))
            .grow(self.speculative_distance());

        let mut closest: Option<shape_cast::Hit> = None;
        let mut closest_ref = shape::Ref::default();
        let mut closest_fraction = query.max_fraction;
        self.broad_phase.query(&bounds, |reference| {
            if excluded(
                reference,
                query.exclude_rigid_body,
                query.exclude_static_body,
            ) {
                return true;
            }
            let pose = shapes.pose_of(*reference);
            let candidate = match &shapes.shape_of(*reference).voxels {
                Some(voxels) => voxel_cast::cast_voxels(
                    &moving,
                    query.translation,
                    &pose,
                    voxels,
                    &tolerances,
                    query.max_fraction,
                ),
                None => shape_cast::against_box(
                    &moving,
                    query.translation,
                    &pose,
                    &tolerances,
                    query.max_fraction,
                ),
            };
            if !candidate.hit {
                return true;
            }
            let closest_shape = closest.as_ref().map(|_| &closest_ref);
            if beats_closest(
                candidate.fraction,
                closest_fraction,
                reference,
                closest_shape,
            ) {
                closest_fraction = candidate.fraction;
                closest_ref = *reference;
                closest = Some(shape_cast::Hit {
                    rigid_body: reference.rigid,
                    static_body: reference.fixed,
                    shape: reference.shape,
                    position: candidate.position,
                    normal: candidate.normal,
                    fraction: candidate.fraction,
                    initial_overlap: candidate.initial_overlap,
                });
            }
            true
        });
        closest
    }

    /// Collects the penetrating contact points between a box and the world
    /// into `out` and returns how many were written, from the lowest-ordered
    /// candidate shapes. Returns zero for an empty `out`, a non-finite pose
    /// or half extents below the minimum box size.
    pub fn shape_overlap(
        &mut self,
        query: &shape_cast::OverlapQuery,
        out: &mut [shape_cast::OverlapContact],
    ) -> usize {
        if out.is_empty()
            || !is_finite(query.at.origin)
            || !is_finite_basis(&query.at.basis)
            || !valid_query_extents(query.half_extents)
        {
            return 0;
        }
        self.prepare_queries();
        self.collect_overlaps(query, out)
    }

    /// Finds the lowest-ordered candidate shapes near a box, sorted by packed
    /// shape order.
    fn overlap_candidates(
        &self,
        query: &shape_cast::OverlapQuery,
        moving: &BoxPose,
    ) -> Vec<shape::Ref> {
        let bounds = box_aabb(moving).grow(self.speculative_distance());
        let mut candidates: Vec<shape::Ref> = Vec::with_capacity(MAX_OVERLAP_CANDIDATES);
        self.broad_phase.query(&bounds, |reference| {
            if excluded(
                reference,
                query.exclude_rigid_body,
                query.exclude_static_body,
            ) {
                return true;
            }
            let key = shape::pack(*reference);
            if candidates.len() == MAX_OVERLAP_CANDIDATES
                && key >= shape::pack(candidates[candidates.len() - 1])
            {
                return true;
            }
            if candidates.len() == MAX_OVERLAP_CANDIDATES {
                candidates.pop();
            }
            let position = candidates.partition_point(|held| shape::pack(*held) <= key);
            candidates.insert(position, *reference);
            true
        });
        candidates
    }

    /// Writes the penetrating points of a box against the candidate shapes
    /// into `out`.
    fn collect_overlaps(
        &self,
        query: &shape_cast::OverlapQuery,
        out: &mut [shape_cast::OverlapContact],
    ) -> usize {
        let tolerances = self.tolerances();
        let shapes = self.shapes();
        let moving = BoxPose {
            half_extents: query.half_extents,
            center: query.at.origin,
            basis: query.at.basis,
        };
        let mut count = 0;
        for reference in self.overlap_candidates(query, &moving) {
            if count >= out.len() {
                break;
            }
            let pose = shapes.pose_of(reference);
            let manifolds = match &shapes.shape_of(reference).voxels {
                Some(voxels) => {
                    let clusters = voxel_narrow::collide_box_voxels(
                        (&moving, &Material::default()),
                        (&pose, voxels),
                        &tolerances,
                        &[],
                    );
                    clusters.manifolds[..clusters.count].to_vec()
                }
                None => {
                    let mut manifold = Manifold::default();
                    collide_boxes(&moving, &pose, &tolerances, &mut manifold);
                    vec![manifold]
                }
            };
            for manifold in &manifolds {
                for point in &manifold.points[..manifold.point_count as usize] {
                    if count >= out.len() {
                        break;
                    }
                    if point.separation >= 0.0 {
                        continue;
                    }
                    out[count] = shape_cast::OverlapContact {
                        rigid_body: reference.rigid,
                        static_body: reference.fixed,
                        shape: reference.shape,
                        position: point.point,
                        normal: -manifold.normal,
                        depth: -point.separation,
                    };
                    count += 1;
                }
            }
        }
        count
    }
}
