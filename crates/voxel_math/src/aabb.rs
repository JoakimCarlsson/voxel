//! Axis-aligned bounding box.

use crate::vec3::Vec3;

/// Axis-aligned bounding box given by its minimum and maximum corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Aabb {
    /// Minimum corner.
    pub min: Vec3,
    /// Maximum corner.
    pub max: Vec3,
}

impl Aabb {
    /// Builds a box from its corners.
    #[inline]
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// Reports whether two boxes overlap, touching included.
    #[inline]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    /// Reports whether this box fully contains `inner`.
    #[inline]
    pub fn contains(&self, inner: &Self) -> bool {
        self.min.x <= inner.min.x
            && self.min.y <= inner.min.y
            && self.min.z <= inner.min.z
            && self.max.x >= inner.max.x
            && self.max.y >= inner.max.y
            && self.max.z >= inner.max.z
    }

    /// Returns the smallest box containing both, using the component-wise
    /// [`Vec3::min`] and [`Vec3::max`].
    #[inline]
    pub fn merge(&self, other: &Self) -> Self {
        Self::new(self.min.min(other.min), self.max.max(other.max))
    }

    /// Expands the box by a margin on every side.
    #[inline]
    pub fn grow(&self, margin: f32) -> Self {
        let margin = Vec3::new(margin, margin, margin);
        Self::new(self.min - margin, self.max + margin)
    }

    /// Returns the total surface area, `2 * (dx*dy + dy*dz + dz*dx)`.
    #[inline]
    pub fn surface_area(&self) -> f32 {
        let d = self.max - self.min;
        2.0 * (d.x * d.y + d.y * d.z + d.z * d.x)
    }

    /// Returns the centre, `(min + max) * 0.5`.
    #[inline]
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
}
