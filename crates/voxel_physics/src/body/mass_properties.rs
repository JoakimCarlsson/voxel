//! Mass, centre of mass, inertia and extents of a compound of boxes.

use crate::shape::Cuboid;
use voxel_math::{Basis, Vec3, select_min};

/// Aggregate mass, centre of mass, inertia and extents of a compound of boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MassProperties {
    /// Total mass in kilograms.
    pub mass: f32,
    /// Centre of mass in body space.
    pub center: Vec3,
    /// Inertia tensor about the centre of mass in body space.
    pub inertia: Basis,
    /// Smallest half extent of any box.
    pub min_extent: f32,
    /// Per-axis farthest reach of any box corner from the centre of mass.
    pub max_extent: Vec3,
    /// Whether the total mass is positive.
    pub valid: bool,
}

/// Returns the volume of a box in cubic metres, `8 * hx * hy * hz`.
pub fn box_volume(half_extents: Vec3) -> f32 {
    8.0 * half_extents.x * half_extents.y * half_extents.z
}

/// Returns the diagonal inertia tensor of a solid box about its own centre.
pub fn box_inertia(mass: f32, h: Vec3) -> Basis {
    let third = mass / 3.0;
    Basis::new(
        Vec3::new(third * (h.y * h.y + h.z * h.z), 0.0, 0.0),
        Vec3::new(0.0, third * (h.x * h.x + h.z * h.z), 0.0),
        Vec3::new(0.0, 0.0, third * (h.x * h.x + h.y * h.y)),
    )
}

/// Returns the parallel-axis term that moves an inertia tensor by an offset,
/// `(dot(o, o) * I - outer(o, o)) * mass`.
pub fn steiner(mass: f32, offset: Vec3) -> Basis {
    (Basis::scaled_identity(offset.dot(offset)) - Basis::outer(offset, offset)) * mass
}

/// Returns the mass of a box shape, its density times its volume.
fn shape_mass(shape: &Cuboid) -> f32 {
    shape.material.density * box_volume(shape.half_extents)
}

/// Returns the eight corners of a box with half extents `h`, x fastest.
fn box_corners(h: Vec3) -> [Vec3; 8] {
    [
        Vec3::new(-h.x, -h.y, -h.z),
        Vec3::new(h.x, -h.y, -h.z),
        Vec3::new(-h.x, h.y, -h.z),
        Vec3::new(h.x, h.y, -h.z),
        Vec3::new(-h.x, -h.y, h.z),
        Vec3::new(h.x, -h.y, h.z),
        Vec3::new(-h.x, h.y, h.z),
        Vec3::new(h.x, h.y, h.z),
    ]
}

/// Combines box shapes into one set of mass properties about their combined
/// centre of mass. When the total mass is not positive the mass is 1, the
/// inertia is the identity and `valid` is false.
pub fn compute(shapes: &[Cuboid]) -> MassProperties {
    let mut result = MassProperties::default();
    let mut total_mass = 0.0_f32;
    let mut weighted_center = Vec3::ZERO;
    for shape in shapes {
        let mass = shape_mass(shape);
        total_mass += mass;
        weighted_center += shape.transform.origin * mass;
    }
    if total_mass <= 0.0 {
        result.mass = 1.0;
        result.inertia = Basis::IDENTITY;
        return result;
    }
    result.valid = true;
    result.mass = total_mass;
    result.center = weighted_center / total_mass;

    let mut inertia = Basis::IDENTITY * 0.0;
    result.min_extent = f32::MAX;
    for shape in shapes {
        let mass = shape_mass(shape);
        let rotation = shape.transform.basis;
        let local = box_inertia(mass, shape.half_extents);
        let rotated = rotation * local * rotation.transposed();
        let offset = shape.transform.origin - result.center;
        inertia = inertia + rotated + steiner(mass, offset);

        let h = shape.half_extents;
        result.min_extent = [h.x, h.y, h.z]
            .into_iter()
            .fold(result.min_extent, select_min);
        for corner in box_corners(h) {
            let world = rotation * corner + offset;
            result.max_extent = result.max_extent.max(world.abs());
        }
    }
    result.inertia = inertia;
    result
}
