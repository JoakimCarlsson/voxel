//! Plain data of the contact solver: lane-wise vectors, body states and the
//! constraint records the kernels read and write.
//!
//! The constraint types are generic over the lane value `F` and the lane count
//! so that a bundle of constraints, one contact per lane, shares the layout of
//! the scalar constraint, which is the one-lane bundle `f32`. The arithmetic is
//! generic over [`Lane`], so every width runs the same expressions and each
//! lane gets the bits the scalar kernels give that contact alone.

use std::ops::{Add, Mul, Sub};

use voxel_math::{Basis, Quat, Vec3};

use crate::lane::Lane;

/// Most points a constraint holds.
pub const MAX_POINTS: usize = 4;

/// Index value meaning that no body or contact fills a lane.
pub const NULL_INDEX: u32 = 0xFFFF_FFFF;

/// Three-component vector whose components are scalars or lanes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3<F> {
    /// X component.
    pub x: F,
    /// Y component.
    pub y: F,
    /// Z component.
    pub z: F,
}

/// Quaternion whose components are scalars or lanes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Q4<F> {
    /// X component.
    pub x: F,
    /// Y component.
    pub y: F,
    /// Z component.
    pub z: F,
    /// W component.
    pub w: F,
}

/// Symmetric 3x3 matrix stored as its six unique components.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sym3<F> {
    /// Row one, column one.
    pub xx: F,
    /// Row one, column two.
    pub xy: F,
    /// Row one, column three.
    pub xz: F,
    /// Row two, column two.
    pub yy: F,
    /// Row two, column three.
    pub yz: F,
    /// Row three, column three.
    pub zz: F,
}

impl<F: Lane> Add for V3<F> {
    type Output = Self;

    /// Adds component-wise.
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl<F: Lane> Sub for V3<F> {
    type Output = Self;

    /// Subtracts component-wise.
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

impl<F: Lane> Mul<F> for V3<F> {
    type Output = Self;

    /// Scales every component.
    #[inline(always)]
    fn mul(self, scale: F) -> Self {
        Self {
            x: self.x * scale,
            y: self.y * scale,
            z: self.z * scale,
        }
    }
}

impl<F: Lane> V3<F> {
    /// Returns the dot product, summed left to right.
    #[inline(always)]
    pub fn dot(self, other: Self) -> F {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Returns the cross product `self x other`.
    #[inline(always)]
    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }
}

impl V3<f32> {
    /// Converts a vector to its solver form.
    pub fn from_vec3(v: Vec3) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }

    /// Converts back to a vector.
    pub fn to_vec3(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
}

impl Sym3<f32> {
    /// Packs a symmetric basis into six components; only its upper triangle is
    /// read.
    pub fn from_basis(m: &Basis) -> Self {
        Self {
            xx: m.x.x,
            xy: m.x.y,
            xz: m.x.z,
            yy: m.y.y,
            yz: m.y.z,
            zz: m.z.z,
        }
    }
}

impl<F: Lane> Sym3<F> {
    /// Multiplies the matrix by a vector.
    #[inline(always)]
    pub fn multiply(&self, v: V3<F>) -> V3<F> {
        V3 {
            x: self.xx * v.x + self.xy * v.y + self.xz * v.z,
            y: self.xy * v.x + self.yy * v.y + self.yz * v.z,
            z: self.xz * v.x + self.yz * v.y + self.zz * v.z,
        }
    }
}

impl<F: Lane> Q4<F> {
    /// Rotates a vector by this unit quaternion as `v + t * w + cross(u, t)`
    /// with `u` the vector part and `t = cross(u, v) * 2`.
    #[inline(always)]
    pub fn rotate(&self, v: V3<F>) -> V3<F> {
        let axis = V3 {
            x: self.x,
            y: self.y,
            z: self.z,
        };
        let t = axis.cross(v) * F::splat(2.0);
        v + t * self.w + axis.cross(t)
    }
}

impl Q4<f32> {
    /// Converts a quaternion to its solver form.
    pub fn from_quat(q: Quat) -> Self {
        Self {
            x: q.x,
            y: q.y,
            z: q.z,
            w: q.w,
        }
    }
}

/// Per-body velocities and accumulated pose delta, padded to 64 bytes so that
/// four-lane loads can read each group of four floats.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C, align(16))]
pub struct BodyState {
    /// Linear velocity.
    pub velocity: Vec3,
    /// Padding that keeps the velocity a four-float group.
    pub pad_velocity: f32,
    /// Angular velocity.
    pub angular_velocity: Vec3,
    /// Padding that keeps the angular velocity a four-float group.
    pub pad_angular: f32,
    /// Position accumulated over the substeps.
    pub delta_position: Vec3,
    /// Padding that keeps the position delta a four-float group.
    pub pad_position: f32,
    /// Rotation accumulated over the substeps.
    pub delta_rotation: Quat,
}

const _: () = assert!(size_of::<BodyState>() == 64);

/// Solver data of one contact point: anchors, effective mass, impulses and
/// lever arm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointConstraint<F> {
    /// Anchor relative to the centre of body a.
    pub anchor_a: V3<F>,
    /// Anchor relative to the centre of body b.
    pub anchor_b: V3<F>,
    /// Separation with the anchors' initial offset removed.
    pub base_separation: F,
    /// Effective mass along the normal.
    pub normal_mass: F,
    /// Approach speed along the normal before the solve.
    pub relative_velocity: F,
    /// Accumulated normal impulse.
    pub normal_impulse: F,
    /// Normal impulse summed over the substeps.
    pub total_normal_impulse: F,
    /// Largest normal impulse of any substep.
    pub peak_normal_impulse: F,
    /// Distance from the friction anchor, which weights the twist budget.
    pub lever_arm: F,
}

/// Solver data of one contact manifold, or of a bundle of `LANES` manifolds:
/// bodies, mass properties, softness, friction and up to four points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactConstraint<F, const LANES: usize> {
    /// Body slot of shape a in each lane.
    pub body_a: [u32; LANES],
    /// Body slot of shape b in each lane.
    pub body_b: [u32; LANES],
    /// Contact index in each lane, or [`NULL_INDEX`] for an empty lane.
    pub contact: [u32; LANES],
    /// Points solved; the largest count of any lane in a bundle.
    pub point_count: u32,
    /// Inverse mass of body a.
    pub inverse_mass_a: F,
    /// Inverse mass of body b.
    pub inverse_mass_b: F,
    /// World inverse inertia of body a.
    pub inverse_inertia_a: Sym3<F>,
    /// World inverse inertia of body b.
    pub inverse_inertia_b: Sym3<F>,
    /// Contact normal.
    pub normal: V3<F>,
    /// First friction tangent.
    pub tangent1: V3<F>,
    /// Second friction tangent.
    pub tangent2: V3<F>,
    /// Softness bias rate.
    pub bias_rate: F,
    /// Softness mass scale.
    pub mass_scale: F,
    /// Softness impulse scale.
    pub impulse_scale: F,
    /// Friction coefficient.
    pub friction: F,
    /// Restitution.
    pub restitution: F,
    /// Rolling resistance.
    pub rolling_resistance: F,
    /// Point constraints; the first `point_count` are live.
    pub points: [PointConstraint<F>; MAX_POINTS],
    /// Friction anchor relative to the centre of body a.
    pub friction_anchor_a: V3<F>,
    /// Friction anchor relative to the centre of body b.
    pub friction_anchor_b: V3<F>,
    /// Tangent effective mass, xx entry.
    pub tangent_mass_xx: F,
    /// Tangent effective mass, xy entry.
    pub tangent_mass_xy: F,
    /// Tangent effective mass, yy entry.
    pub tangent_mass_yy: F,
    /// Accumulated impulse along the first tangent.
    pub tangent_impulse_x: F,
    /// Accumulated impulse along the second tangent.
    pub tangent_impulse_y: F,
    /// Effective mass about the normal.
    pub twist_mass: F,
    /// Accumulated twist impulse.
    pub twist_impulse: F,
    /// Effective mass of the rolling constraint.
    pub rolling_mass: Sym3<F>,
    /// Accumulated rolling impulse.
    pub rolling_impulse: V3<F>,
}

impl<F: Copy + Default, const LANES: usize> Default for ContactConstraint<F, LANES> {
    /// Returns a constraint with every value zero and every index zero.
    fn default() -> Self {
        Self {
            body_a: [0; LANES],
            body_b: [0; LANES],
            contact: [0; LANES],
            point_count: 0,
            inverse_mass_a: F::default(),
            inverse_mass_b: F::default(),
            inverse_inertia_a: Sym3::default(),
            inverse_inertia_b: Sym3::default(),
            normal: V3::default(),
            tangent1: V3::default(),
            tangent2: V3::default(),
            bias_rate: F::default(),
            mass_scale: F::default(),
            impulse_scale: F::default(),
            friction: F::default(),
            restitution: F::default(),
            rolling_resistance: F::default(),
            points: [PointConstraint::default(); MAX_POINTS],
            friction_anchor_a: V3::default(),
            friction_anchor_b: V3::default(),
            tangent_mass_xx: F::default(),
            tangent_mass_xy: F::default(),
            tangent_mass_yy: F::default(),
            tangent_impulse_x: F::default(),
            tangent_impulse_y: F::default(),
            twist_mass: F::default(),
            twist_impulse: F::default(),
            rolling_mass: Sym3::default(),
            rolling_impulse: V3::default(),
        }
    }
}

/// The constraint of one contact, as the overflow list and the scalar kernels
/// use it.
pub type ScalarConstraint = ContactConstraint<f32, 1>;

/// Applies a function to each component pair of two vectors.
fn zip_vec<A, B>(a: &mut V3<A>, b: &V3<B>, f: &mut impl FnMut(&mut A, &B)) {
    f(&mut a.x, &b.x);
    f(&mut a.y, &b.y);
    f(&mut a.z, &b.z);
}

/// Applies a function to each component pair of two symmetric matrices.
fn zip_sym<A, B>(a: &mut Sym3<A>, b: &Sym3<B>, f: &mut impl FnMut(&mut A, &B)) {
    f(&mut a.xx, &b.xx);
    f(&mut a.xy, &b.xy);
    f(&mut a.xz, &b.xz);
    f(&mut a.yy, &b.yy);
    f(&mut a.yz, &b.yz);
    f(&mut a.zz, &b.zz);
}

/// Applies a function to every value field of two constraints, pairing the
/// fields of `a` with the same fields of `b`. Indices and the point count are
/// skipped.
pub fn zip_constraint_values<A, B, const N: usize, const M: usize>(
    a: &mut ContactConstraint<A, N>,
    b: &ContactConstraint<B, M>,
    f: &mut impl FnMut(&mut A, &B),
) {
    f(&mut a.inverse_mass_a, &b.inverse_mass_a);
    f(&mut a.inverse_mass_b, &b.inverse_mass_b);
    zip_sym(&mut a.inverse_inertia_a, &b.inverse_inertia_a, f);
    zip_sym(&mut a.inverse_inertia_b, &b.inverse_inertia_b, f);
    zip_vec(&mut a.normal, &b.normal, f);
    zip_vec(&mut a.tangent1, &b.tangent1, f);
    zip_vec(&mut a.tangent2, &b.tangent2, f);
    f(&mut a.bias_rate, &b.bias_rate);
    f(&mut a.mass_scale, &b.mass_scale);
    f(&mut a.impulse_scale, &b.impulse_scale);
    f(&mut a.friction, &b.friction);
    f(&mut a.restitution, &b.restitution);
    f(&mut a.rolling_resistance, &b.rolling_resistance);
    for (pa, pb) in a.points.iter_mut().zip(&b.points) {
        zip_vec(&mut pa.anchor_a, &pb.anchor_a, f);
        zip_vec(&mut pa.anchor_b, &pb.anchor_b, f);
        f(&mut pa.base_separation, &pb.base_separation);
        f(&mut pa.normal_mass, &pb.normal_mass);
        f(&mut pa.relative_velocity, &pb.relative_velocity);
        f(&mut pa.normal_impulse, &pb.normal_impulse);
        f(&mut pa.total_normal_impulse, &pb.total_normal_impulse);
        f(&mut pa.peak_normal_impulse, &pb.peak_normal_impulse);
        f(&mut pa.lever_arm, &pb.lever_arm);
    }
    zip_vec(&mut a.friction_anchor_a, &b.friction_anchor_a, f);
    zip_vec(&mut a.friction_anchor_b, &b.friction_anchor_b, f);
    f(&mut a.tangent_mass_xx, &b.tangent_mass_xx);
    f(&mut a.tangent_mass_xy, &b.tangent_mass_xy);
    f(&mut a.tangent_mass_yy, &b.tangent_mass_yy);
    f(&mut a.tangent_impulse_x, &b.tangent_impulse_x);
    f(&mut a.tangent_impulse_y, &b.tangent_impulse_y);
    f(&mut a.twist_mass, &b.twist_mass);
    f(&mut a.twist_impulse, &b.twist_impulse);
    zip_sym(&mut a.rolling_mass, &b.rolling_mass, f);
    zip_vec(&mut a.rolling_impulse, &b.rolling_impulse, f);
}
