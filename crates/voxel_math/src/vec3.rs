//! The three-component float vector.

use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

use crate::scalar::{select_greater, select_lesser};

/// A three-component float vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Vec3 {
    /// The x component.
    pub x: f32,
    /// The y component.
    pub y: f32,
    /// The z component.
    pub z: f32,
}

impl Vec3 {
    /// The zero vector.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    /// Creates a vector from its components.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Creates a vector from an array.
    pub const fn from_array(array: [f32; 3]) -> Self {
        let [x, y, z] = array;
        Self { x, y, z }
    }

    /// The components as an array.
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// The dot product.
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// The cross product.
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    /// Interpolates from `self` to `other` as `self + (other - self) * t`.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }

    /// The Euclidean length.
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The vector divided by its length; a zero vector is not guarded and
    /// yields NaN components.
    pub fn normalize(self) -> Self {
        self / self.length()
    }

    /// The component-wise minimum, taking `a.x < b.x ? a.x : b.x` per
    /// component, so ties and NaN take the component of `other`.
    pub fn min(self, other: Self) -> Self {
        Self::new(
            select_lesser(self.x, other.x),
            select_lesser(self.y, other.y),
            select_lesser(self.z, other.z),
        )
    }

    /// The component-wise maximum, taking `a.x > b.x ? a.x : b.x` per
    /// component, so ties and NaN take the component of `other`.
    pub fn max(self, other: Self) -> Self {
        Self::new(
            select_greater(self.x, other.x),
            select_greater(self.y, other.y),
            select_greater(self.z, other.z),
        )
    }

    /// The component-wise absolute value, computed as `a < 0 ? -a : a`, so
    /// negative zero stays negative zero.
    pub fn abs(self) -> Self {
        Self::new(
            abs_component(self.x),
            abs_component(self.y),
            abs_component(self.z),
        )
    }
}

/// Returns `-value` when `value < 0.0` and `value` otherwise.
fn abs_component(value: f32) -> f32 {
    if value < 0.0 { -value } else { value }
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

impl Div<f32> for Vec3 {
    type Output = Self;

    /// Divides every component.
    fn div(self, divisor: f32) -> Self {
        Self::new(self.x / divisor, self.y / divisor, self.z / divisor)
    }
}

impl Mul<Vec3> for f32 {
    type Output = Vec3;

    /// Scales every component.
    fn mul(self, vector: Vec3) -> Vec3 {
        vector * self
    }
}

impl AddAssign for Vec3 {
    /// Adds component-wise in place.
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl SubAssign for Vec3 {
    /// Subtracts component-wise in place.
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl MulAssign<f32> for Vec3 {
    /// Scales every component in place.
    fn mul_assign(&mut self, scale: f32) {
        *self = *self * scale;
    }
}
