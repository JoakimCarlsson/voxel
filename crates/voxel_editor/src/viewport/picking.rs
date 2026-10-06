//! Ray casting against oriented boxes, planes and lines for picking and for
//! the transform gizmo.

use voxel_math::{Aabb, Transform, Vec3, select_max, select_min};

/// Below this a direction component or denominator counts as parallel.
const PARALLEL_EPSILON: f32 = 1e-6;

/// A world-space ray.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PickRay {
    /// Where the ray starts.
    pub origin: Vec3,
    /// The direction of the ray.
    pub direction: Vec3,
}

/// An oriented box offered to a pick: who owns it, where it sits and its local
/// extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickBox<N> {
    /// The node the box belongs to.
    pub node: N,
    /// The local-to-world transform of the box.
    pub transform: Transform,
    /// The box in local space.
    pub local: Aabb,
}

/// The node a ray hit and the distance along the ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickResult<N> {
    /// The node that was hit.
    pub node: N,
    /// The distance along the ray.
    pub distance: f32,
}

/// Returns one component of a vector: 0 for x, 1 for y, anything else for z.
fn component(value: Vec3, axis: usize) -> f32 {
    match axis {
        0 => value.x,
        1 => value.y,
        _ => value.z,
    }
}

/// Intersects a ray with a transformed box; the distance along the ray, or
/// none on a miss, and 0 when the origin is inside.
pub fn ray_box_distance(ray: &PickRay, transform: &Transform, local: &Aabb) -> Option<f32> {
    let inverse_basis = transform.basis.inverse();
    let origin = inverse_basis * (ray.origin - transform.origin);
    let direction = inverse_basis * ray.direction;

    let mut near_hit = 0.0_f32;
    let mut far_hit = f32::MAX;
    for axis in 0..3 {
        let slope = component(direction, axis);
        let start = component(origin, axis);
        let low = component(local.min, axis);
        let high = component(local.max, axis);
        if slope.abs() < PARALLEL_EPSILON {
            if start < low || start > high {
                return None;
            }
            continue;
        }
        let mut entry = (low - start) / slope;
        let mut exit = (high - start) / slope;
        if entry > exit {
            std::mem::swap(&mut entry, &mut exit);
        }
        near_hit = select_max(near_hit, entry);
        far_hit = select_min(far_hit, exit);
        if near_hit > far_hit {
            return None;
        }
    }
    Some(near_hit)
}

/// Finds the nearest box a ray hits; the first of equally distant boxes wins.
pub fn pick_boxes<N: Copy>(
    boxes: impl IntoIterator<Item = PickBox<N>>,
    ray: &PickRay,
) -> Option<PickResult<N>> {
    let mut best: Option<PickResult<N>> = None;
    let mut best_distance = f32::MAX;
    for candidate in boxes {
        let Some(distance) = ray_box_distance(ray, &candidate.transform, &candidate.local) else {
            continue;
        };
        if distance >= best_distance {
            continue;
        }
        best_distance = distance;
        best = Some(PickResult {
            node: candidate.node,
            distance,
        });
    }
    best
}

/// Intersects a ray with a plane; none when the ray is parallel to the plane
/// or points away from it.
pub fn ray_plane_point(ray: &PickRay, plane_origin: Vec3, plane_normal: Vec3) -> Option<Vec3> {
    let denominator = ray.direction.dot(plane_normal);
    if denominator.abs() < PARALLEL_EPSILON {
        return None;
    }
    let travel = (plane_origin - ray.origin).dot(plane_normal) / denominator;
    if travel < 0.0 {
        return None;
    }
    Some(ray.origin + (ray.direction * travel))
}

/// Finds the point on an infinite line that is closest to a ray; the line
/// origin when the line is parallel to the ray.
pub fn closest_point_on_axis(ray: &PickRay, axis_origin: Vec3, axis_direction: Vec3) -> Vec3 {
    let between = axis_origin - ray.origin;
    let axis_dot_ray = axis_direction.dot(ray.direction);
    let denominator = 1.0 - (axis_dot_ray * axis_dot_ray);
    if denominator.abs() < PARALLEL_EPSILON {
        return axis_origin;
    }
    let along =
        ((axis_dot_ray * between.dot(ray.direction)) - between.dot(axis_direction)) / denominator;
    axis_origin + (axis_direction * along)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of one meter centred on the origin.
    fn unit_box() -> Aabb {
        Aabb::new(Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5))
    }

    /// A ray from z = 5 looking down the negative z axis.
    fn forward() -> PickRay {
        PickRay {
            origin: Vec3::new(0.0, 0.0, 5.0),
            direction: Vec3::new(0.0, 0.0, -1.0),
        }
    }

    /// Tells whether two floats agree.
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// Tells whether two vectors agree.
    fn near_vec(a: Vec3, b: Vec3) -> bool {
        near(a.x, b.x) && near(a.y, b.y) && near(a.z, b.z)
    }

    #[test]
    fn ray_hits_misses_and_moves_with_the_transform() {
        let hit = ray_box_distance(&forward(), &Transform::IDENTITY, &unit_box());
        assert!(hit.is_some_and(|d| near(d, 4.5)));

        let away = PickRay {
            origin: Vec3::new(0.0, 0.0, 5.0),
            direction: Vec3::new(0.0, 1.0, 0.0),
        };
        assert!(ray_box_distance(&away, &Transform::IDENTITY, &unit_box()).is_none());

        let parallel = PickRay {
            origin: Vec3::new(0.0, 9.0, 5.0),
            direction: Vec3::new(0.0, 0.0, -1.0),
        };
        assert!(ray_box_distance(&parallel, &Transform::IDENTITY, &unit_box()).is_none());

        let mut moved = Transform::IDENTITY;
        moved.origin = Vec3::new(0.0, 0.0, -10.0);
        let far = ray_box_distance(&forward(), &moved, &unit_box());
        assert!(far.is_some_and(|d| near(d, 14.5)));
    }

    #[test]
    fn plane_and_axis_queries() {
        let plane = ray_plane_point(&forward(), Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0));
        assert!(plane.is_some_and(|p| near_vec(p, Vec3::ZERO)));
        assert!(ray_plane_point(&forward(), Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0)).is_none());

        let ray = PickRay {
            origin: Vec3::new(2.0, 3.0, 0.0),
            direction: Vec3::new(0.0, 0.0, -1.0),
        };
        let on_axis = closest_point_on_axis(&ray, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0));
        assert!(near_vec(on_axis, Vec3::new(2.0, 0.0, 0.0)));
    }

    #[test]
    fn nearest_box_wins() {
        let near_box = PickBox {
            node: 1_u32,
            transform: Transform::IDENTITY,
            local: unit_box(),
        };
        let mut far_transform = Transform::IDENTITY;
        far_transform.origin = Vec3::new(0.0, 0.0, -4.0);
        let far_box = PickBox {
            node: 2_u32,
            transform: far_transform,
            local: unit_box(),
        };
        let picked = pick_boxes([far_box, near_box], &forward());
        assert_eq!(picked.map(|p| p.node), Some(1));

        let behind = PickRay {
            origin: Vec3::new(0.0, 20.0, 5.0),
            direction: Vec3::new(0.0, 1.0, 0.0),
        };
        assert!(pick_boxes([far_box, near_box], &behind).is_none());
    }
}
