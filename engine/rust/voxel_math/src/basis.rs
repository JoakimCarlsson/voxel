//! The 3x3 basis and the affine transform built on it.

use crate::vec3::Vec3;

/// A 3x3 matrix stored as its three columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    /// The first column.
    pub x: Vec3,
    /// The second column.
    pub y: Vec3,
    /// The third column.
    pub z: Vec3,
}

impl Basis {
    /// The identity basis.
    pub const IDENTITY: Self = Self::new(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );

    /// Creates a basis from its columns.
    pub const fn new(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self { x, y, z }
    }

    /// Transforms a vector.
    pub fn apply(&self, vector: Vec3) -> Vec3 {
        self.x * vector.x + self.y * vector.y + self.z * vector.z
    }

    /// Composes two bases; the result applies `other` first, then `self`.
    pub fn compose(&self, other: &Self) -> Self {
        Self::new(
            self.apply(other.x),
            self.apply(other.y),
            self.apply(other.z),
        )
    }

    /// The transposed basis.
    pub fn transposed(&self) -> Self {
        Self::new(
            Vec3::new(self.x.x, self.y.x, self.z.x),
            Vec3::new(self.x.y, self.y.y, self.z.y),
            Vec3::new(self.x.z, self.y.z, self.z.z),
        )
    }

    /// The determinant.
    pub fn determinant(&self) -> f32 {
        self.x.dot(self.y.cross(self.z))
    }
}

/// An affine transform of a basis and an origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// The rotation and mirroring.
    pub basis: Basis,
    /// The position.
    pub origin: Vec3,
}

impl Transform {
    /// The identity transform.
    pub const IDENTITY: Self = Self {
        basis: Basis::IDENTITY,
        origin: Vec3::new(0.0, 0.0, 0.0),
    };

    /// Composes two transforms; the result applies `other` first, then `self`.
    pub fn compose(&self, other: &Self) -> Self {
        Self {
            basis: self.basis.compose(&other.basis),
            origin: self.basis.apply(other.origin) + self.origin,
        }
    }

    /// The inverse of a transform whose basis is orthonormal.
    pub fn inverse_orthonormal(&self) -> Self {
        let basis = self.basis.transposed();
        Self {
            basis,
            origin: -basis.apply(self.origin),
        }
    }
}
