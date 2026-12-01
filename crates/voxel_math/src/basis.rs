//! The 3x3 basis and the affine transform built on it.

use std::ops::{Add, Mul, Sub};

use crate::vec3::Vec3;

/// A 3x3 matrix stored as its three columns.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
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
    #[inline]
    pub const fn new(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self { x, y, z }
    }

    /// Transforms a vector.
    #[inline]
    pub fn apply(&self, vector: Vec3) -> Vec3 {
        self.x * vector.x + self.y * vector.y + self.z * vector.z
    }

    /// Composes two bases; the result applies `other` first, then `self`.
    #[inline]
    pub fn compose(&self, other: &Self) -> Self {
        Self::new(
            self.apply(other.x),
            self.apply(other.y),
            self.apply(other.z),
        )
    }

    /// The transposed basis.
    #[inline]
    pub fn transposed(&self) -> Self {
        Self::new(
            Vec3::new(self.x.x, self.y.x, self.z.x),
            Vec3::new(self.x.y, self.y.y, self.z.y),
            Vec3::new(self.x.z, self.y.z, self.z.z),
        )
    }

    /// The determinant.
    #[inline]
    pub fn determinant(&self) -> f32 {
        self.x.dot(self.y.cross(self.z))
    }

    /// The identity basis scaled uniformly by `scale`, with the off-diagonal
    /// entries positive zero.
    #[inline]
    pub fn scaled_identity(scale: f32) -> Self {
        Self::new(
            Vec3::new(scale, 0.0, 0.0),
            Vec3::new(0.0, scale, 0.0),
            Vec3::new(0.0, 0.0, scale),
        )
    }

    /// The outer product `a * transpose(b)`, whose columns are `a * b.x`,
    /// `a * b.y` and `a * b.z`.
    #[inline]
    pub fn outer(a: Vec3, b: Vec3) -> Self {
        Self::new(a * b.x, a * b.y, a * b.z)
    }

    /// The inverse built from cross products and one reciprocal, or the
    /// identity when the determinant is exactly zero.
    #[inline]
    pub fn inverse(&self) -> Self {
        let r0 = self.y.cross(self.z);
        let r1 = self.z.cross(self.x);
        let r2 = self.x.cross(self.y);
        let determinant = self.x.dot(r0);
        if determinant == 0.0 {
            return Self::IDENTITY;
        }
        let scale = 1.0 / determinant;
        Self::new(r0 * scale, r1 * scale, r2 * scale).transposed()
    }
}

impl Default for Basis {
    /// The identity basis.
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mul<Vec3> for Basis {
    type Output = Vec3;

    /// Transforms a vector as `x * v.x + y * v.y + z * v.z`.
    #[inline]
    fn mul(self, vector: Vec3) -> Vec3 {
        self.apply(vector)
    }
}

impl Mul<Basis> for Basis {
    type Output = Basis;

    /// Composes two bases; the result applies `other` first, then `self`.
    #[inline]
    fn mul(self, other: Basis) -> Basis {
        self.compose(&other)
    }
}

impl Mul<f32> for Basis {
    type Output = Basis;

    /// Scales every column.
    #[inline]
    fn mul(self, scalar: f32) -> Basis {
        Basis::new(self.x * scalar, self.y * scalar, self.z * scalar)
    }
}

impl Add for Basis {
    type Output = Basis;

    /// Adds column-wise.
    #[inline]
    fn add(self, other: Basis) -> Basis {
        Basis::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Basis {
    type Output = Basis;

    /// Subtracts column-wise.
    #[inline]
    fn sub(self, other: Basis) -> Basis {
        Basis::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

/// An affine transform of a basis and an origin.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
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
    #[inline]
    pub fn compose(&self, other: &Self) -> Self {
        Self {
            basis: self.basis.compose(&other.basis),
            origin: self.basis.apply(other.origin) + self.origin,
        }
    }

    /// Builds a transform from a basis and an origin.
    #[inline]
    pub const fn new(basis: Basis, origin: Vec3) -> Self {
        Self { basis, origin }
    }

    /// Transforms a point as `basis * point + origin`.
    #[inline]
    pub fn transform_point(&self, point: Vec3) -> Vec3 {
        self.basis.apply(point) + self.origin
    }

    /// The inverse of a transform whose basis is orthonormal.
    #[inline]
    pub fn inverse_orthonormal(&self) -> Self {
        let basis = self.basis.transposed();
        Self {
            basis,
            origin: -basis.apply(self.origin),
        }
    }
}

impl Default for Transform {
    /// The identity transform.
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mul for Transform {
    type Output = Transform;

    /// Composes two transforms; the result applies `other` first, then `self`.
    #[inline]
    fn mul(self, other: Transform) -> Transform {
        self.compose(&other)
    }
}
