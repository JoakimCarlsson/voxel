//! The rotation quaternion, evaluated in a fixed operation order.

use std::ops::Mul;

use crate::basis::Basis;
use crate::vec3::Vec3;

/// A rotation quaternion; the default is the identity.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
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
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    /// The identity rotation.
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// Creates a quaternion from its components.
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// Creates a quaternion from an array of x, y, z and w.
    #[inline]
    pub const fn from_array(array: [f32; 4]) -> Self {
        let [x, y, z, w] = array;
        Self { x, y, z, w }
    }

    /// The components as an array of x, y, z and w.
    #[inline]
    pub const fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }

    /// The conjugate, which is the inverse of a unit quaternion.
    #[inline]
    pub fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// The negation of every component, which is the same rotation.
    #[inline]
    pub fn negated(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, -self.w)
    }

    /// The four-component dot product.
    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// The quaternion scaled to unit length, or the identity when its length is zero.
    #[inline]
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

    /// The quaternion scaled to unit length, or the identity when its length
    /// is not above zero.
    #[inline]
    pub fn normalize(self) -> Self {
        self.normalized()
    }

    /// Rotates a vector by this unit quaternion as
    /// `v + t * w + cross(u, t)` with `u` the vector part and
    /// `t = cross(u, v) * 2`.
    #[inline]
    pub fn rotate(self, vector: Vec3) -> Vec3 {
        let u = Vec3::new(self.x, self.y, self.z);
        let t = u.cross(vector) * 2.0;
        vector + t * self.w + u.cross(t)
    }

    /// Builds a rotation about an axis, which need not be normalized, by an
    /// angle in radians.
    #[inline]
    pub fn from_axis_angle(axis: Vec3, radians: f32) -> Self {
        let half = radians * 0.5;
        let n = axis.normalize() * half.sin();
        Self::new(n.x, n.y, n.z, half.cos())
    }

    /// Converts a rotation basis to a unit quaternion with the branch
    /// order: positive trace first, then the largest diagonal entry.
    #[inline]
    pub fn from_basis(basis: Basis) -> Self {
        let b = basis;
        let trace = b.x.x + b.y.y + b.z.z;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Self::new(
                (b.y.z - b.z.y) / s,
                (b.z.x - b.x.z) / s,
                (b.x.y - b.y.x) / s,
                0.25 * s,
            )
        } else if b.x.x > b.y.y && b.x.x > b.z.z {
            let s = (1.0 + b.x.x - b.y.y - b.z.z).sqrt() * 2.0;
            Self::new(
                0.25 * s,
                (b.y.x + b.x.y) / s,
                (b.z.x + b.x.z) / s,
                (b.y.z - b.z.y) / s,
            )
        } else if b.y.y > b.z.z {
            let s = (1.0 + b.y.y - b.x.x - b.z.z).sqrt() * 2.0;
            Self::new(
                (b.y.x + b.x.y) / s,
                0.25 * s,
                (b.z.y + b.y.z) / s,
                (b.z.x - b.x.z) / s,
            )
        } else {
            let s = (1.0 + b.z.z - b.x.x - b.y.y).sqrt() * 2.0;
            Self::new(
                (b.z.x + b.x.z) / s,
                (b.z.y + b.y.z) / s,
                0.25 * s,
                (b.x.y - b.y.x) / s,
            )
        };
        q.normalize()
    }

    /// Converts this unit quaternion to a rotation basis.
    #[inline]
    pub fn to_basis(self) -> Basis {
        let xx = self.x * self.x;
        let yy = self.y * self.y;
        let zz = self.z * self.z;
        let xy = self.x * self.y;
        let xz = self.x * self.z;
        let yz = self.y * self.z;
        let wx = self.w * self.x;
        let wy = self.w * self.y;
        let wz = self.w * self.z;
        Basis::new(
            Vec3::new(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
            Vec3::new(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
            Vec3::new(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy)),
        )
    }

    /// Advances this rotation by a world-space axis-angle displacement in
    /// radians: `normalize(q + 0.5 * (omega * q))` with `omega` the pure
    /// quaternion of the displacement.
    #[inline]
    pub fn integrate(self, angular_delta: Vec3) -> Self {
        let omega = Self::new(angular_delta.x, angular_delta.y, angular_delta.z, 0.0);
        let derivative = omega * self;
        Self::new(
            self.x + 0.5 * derivative.x,
            self.y + 0.5 * derivative.y,
            self.z + 0.5 * derivative.z,
            self.w + 0.5 * derivative.w,
        )
        .normalize()
    }

    /// Interpolates along the shorter arc from `self` to `other`.
    #[inline]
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
    #[inline]
    fn mul(self, other: Self) -> Self {
        Self::new(
            self.w * other.x + self.x * other.w + self.y * other.z - self.z * other.y,
            self.w * other.y - self.x * other.z + self.y * other.w + self.z * other.x,
            self.w * other.z + self.x * other.y - self.y * other.x + self.z * other.w,
            self.w * other.w - self.x * other.x - self.y * other.y - self.z * other.z,
        )
    }
}
