//! The vector, basis and transform arithmetic of the engine, evaluated in the
//! same order as the C++ math so results match bit for bit.

use std::ops::{Add, Mul, Neg, Sub};

/// A three-component float vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec3 {
    /// The x component.
    pub(crate) x: f32,
    /// The y component.
    pub(crate) y: f32,
    /// The z component.
    pub(crate) z: f32,
}

impl Vec3 {
    /// Creates a vector from its components.
    pub(crate) const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// The dot product.
    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// The cross product.
    fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }
}

impl Add for Vec3 {
    type Output = Self;

    /// Adds component-wise.
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    /// Subtracts component-wise.
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    /// Negates every component.
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    /// Scales every component.
    fn mul(self, scale: f32) -> Self {
        Self::new(self.x * scale, self.y * scale, self.z * scale)
    }
}

/// A 3x3 matrix stored as its three columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Basis {
    /// The first column.
    pub(crate) x: Vec3,
    /// The second column.
    pub(crate) y: Vec3,
    /// The third column.
    pub(crate) z: Vec3,
}

impl Basis {
    /// The identity basis.
    pub(crate) const IDENTITY: Self = Self::new(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );

    /// Creates a basis from its columns.
    pub(crate) const fn new(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self { x, y, z }
    }

    /// Transforms a vector.
    pub(crate) fn apply(&self, vector: Vec3) -> Vec3 {
        self.x * vector.x + self.y * vector.y + self.z * vector.z
    }

    /// Composes two bases; the result applies `other` first, then `self`.
    pub(crate) fn compose(&self, other: &Self) -> Self {
        Self::new(
            self.apply(other.x),
            self.apply(other.y),
            self.apply(other.z),
        )
    }

    /// The transposed basis.
    pub(crate) fn transposed(&self) -> Self {
        Self::new(
            Vec3::new(self.x.x, self.y.x, self.z.x),
            Vec3::new(self.x.y, self.y.y, self.z.y),
            Vec3::new(self.x.z, self.y.z, self.z.z),
        )
    }

    /// The determinant.
    pub(crate) fn determinant(&self) -> f32 {
        self.x.dot(self.y.cross(self.z))
    }
}

/// An affine transform of a basis and an origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transform {
    /// The rotation and mirroring.
    pub(crate) basis: Basis,
    /// The position.
    pub(crate) origin: Vec3,
}
