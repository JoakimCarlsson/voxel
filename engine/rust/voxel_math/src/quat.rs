//! The rotation quaternion, evaluated in the C++ engine's order.

use std::ops::Mul;

/// A rotation quaternion; the default is the identity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    /// The x component.
    pub x: f32,
    /// The y component.
    pub y: f32,
    /// The z component.
    pub z: f32,
    /// The scalar component.
    pub w: f32,
}

impl Default for Quat {
    /// The identity rotation.
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    /// The identity rotation.
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// Creates a quaternion from its components.
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// Creates a quaternion from an array of x, y, z and w.
    pub const fn from_array(array: [f32; 4]) -> Self {
        let [x, y, z, w] = array;
        Self { x, y, z, w }
    }

    /// The components as an array of x, y, z and w.
    pub const fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }

    /// The conjugate, which is the inverse of a unit quaternion.
    pub fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// The negation of every component, which is the same rotation.
    pub fn negated(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, -self.w)
    }

    /// The four-component dot product.
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// The quaternion scaled to unit length, or the identity when its length is zero.
    pub fn normalized(self) -> Self {
        let length = self.dot(self).sqrt();
        if length <= 0.0 {
            return Self::IDENTITY;
        }
        let inverse = 1.0 / length;
        Self::new(
            self.x * inverse,
            self.y * inverse,
            self.z * inverse,
            self.w * inverse,
        )
    }

    /// Interpolates along the shorter arc from `self` to `other`.
    pub fn slerp(self, other: Self, t: f32) -> Self {
        let mut cosine = self.dot(other);
        let mut target = other;
        if cosine < 0.0 {
            target = other.negated();
            cosine = -cosine;
        }
        if cosine > 0.9995 {
            return Self::new(
                self.x + (target.x - self.x) * t,
                self.y + (target.y - self.y) * t,
                self.z + (target.z - self.z) * t,
                self.w + (target.w - self.w) * t,
            )
            .normalized();
        }
        let angle = cosine.acos();
        let sine = angle.sin();
        let from = ((1.0 - t) * angle).sin() / sine;
        let to = (t * angle).sin() / sine;
        Self::new(
            self.x * from + target.x * to,
            self.y * from + target.y * to,
            self.z * from + target.z * to,
            self.w * from + target.w * to,
        )
        .normalized()
    }
}

impl Mul for Quat {
    type Output = Self;

    /// Composes two rotations; the result applies `other` first, then `self`.
    fn mul(self, other: Self) -> Self {
        Self::new(
            self.w * other.x + self.x * other.w + self.y * other.z - self.z * other.y,
            self.w * other.y - self.x * other.z + self.y * other.w + self.z * other.x,
            self.w * other.z + self.x * other.y - self.y * other.x + self.z * other.w,
            self.w * other.w - self.x * other.x - self.y * other.y - self.z * other.z,
        )
    }
}
