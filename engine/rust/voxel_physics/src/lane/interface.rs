//! The lane abstraction of the solver kernels: one trait that scalars, four
//! lane and eight lane vectors implement, so the kernels are written once.
//!
//! Every operation is one correctly rounded IEEE-754 single precision
//! operation per lane, or a comparison or bit selection. Nothing fuses a
//! multiply with an add and nothing approximates a reciprocal or a root, so a
//! lane gives the bits the scalar `f32` implementation gives the same inputs.
//! The maximum and minimum are `a > b ? a : b` and `a < b ? a : b`: a tie or a
//! NaN gives `b`, exactly like `maxps` and `minps`, and unlike `f32::max`.

use std::fmt::{self, Debug};
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Most lanes any [`Lane`] type has.
pub const MAX_WIDTH: usize = 8;

/// A value of `WIDTH` single precision lanes, processed together.
pub trait Lane:
    Copy
    + Debug
    + Send
    + Sync
    + Default
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
{
    /// Number of lanes.
    const WIDTH: usize;

    /// Per-lane result of a comparison.
    type Mask: Copy;

    /// Returns a value with every lane set to `value`.
    fn splat(value: f32) -> Self;

    /// Reads `WIDTH` lanes from the start of a slice.
    ///
    /// # Panics
    ///
    /// Panics when the slice holds fewer than `WIDTH` values.
    fn load(values: &[f32]) -> Self;

    /// Writes the lanes to the start of a slice.
    ///
    /// # Panics
    ///
    /// Panics when the slice holds fewer than `WIDTH` values.
    fn store(self, out: &mut [f32]);

    /// Compares `self > other` per lane; NaN gives false.
    fn greater(self, other: Self) -> Self::Mask;

    /// Compares `self < other` per lane; NaN gives false.
    fn less(self, other: Self) -> Self::Mask;

    /// Compares `self <= other` per lane; NaN gives false.
    fn less_equal(self, other: Self) -> Self::Mask;

    /// Compares `self != other` per lane; NaN gives true.
    fn not_equal(self, other: Self) -> Self::Mask;

    /// Combines two masks with a logical and.
    fn both(a: Self::Mask, b: Self::Mask) -> Self::Mask;

    /// Tests whether any lane of a mask is set.
    fn any(mask: Self::Mask) -> bool;

    /// Chooses `yes` in the lanes where the mask is set and `no` in the others.
    fn select(mask: Self::Mask, yes: Self, no: Self) -> Self;

    /// Takes the square root of every lane.
    fn square_root(self) -> Self;

    /// Takes `self` where `self > other` and `other` otherwise, per lane.
    fn maximum(self, other: Self) -> Self;

    /// Takes `self` where `self < other` and `other` otherwise, per lane.
    fn minimum(self, other: Self) -> Self;

    /// Reads one lane.
    fn lane(self, index: usize) -> f32 {
        let mut values = [0.0_f32; MAX_WIDTH];
        self.store(&mut values);
        values[index]
    }
}

impl Lane for f32 {
    const WIDTH: usize = 1;

    type Mask = bool;

    /// Returns the value itself.
    #[inline(always)]
    fn splat(value: f32) -> Self {
        value
    }

    /// Reads the first value.
    #[inline(always)]
    fn load(values: &[f32]) -> Self {
        values[0]
    }

    /// Writes the value to the first slot.
    #[inline(always)]
    fn store(self, out: &mut [f32]) {
        out[0] = self;
    }

    /// Compares with `>`.
    #[inline(always)]
    fn greater(self, other: Self) -> bool {
        self > other
    }

    /// Compares with `<`.
    #[inline(always)]
    fn less(self, other: Self) -> bool {
        self < other
    }

    /// Compares with `<=`.
    #[inline(always)]
    fn less_equal(self, other: Self) -> bool {
        self <= other
    }

    /// Compares with `!=`.
    #[inline(always)]
    fn not_equal(self, other: Self) -> bool {
        self != other
    }

    /// Combines with `&&`.
    #[inline(always)]
    fn both(a: bool, b: bool) -> bool {
        a && b
    }

    /// Returns the mask.
    #[inline(always)]
    fn any(mask: bool) -> bool {
        mask
    }

    /// Chooses by the mask.
    #[inline(always)]
    fn select(mask: bool, yes: Self, no: Self) -> Self {
        if mask { yes } else { no }
    }

    /// Takes the square root.
    #[inline(always)]
    fn square_root(self) -> Self {
        self.sqrt()
    }

    /// Takes `a > b ? a : b`.
    #[inline(always)]
    fn maximum(self, other: Self) -> Self {
        if self > other { self } else { other }
    }

    /// Takes `a < b ? a : b`.
    #[inline(always)]
    fn minimum(self, other: Self) -> Self {
        if self < other { self } else { other }
    }
}

/// Writes the lanes of a value as a list, for the `Debug` implementations of
/// the vector types.
pub(crate) fn write_list<L: Lane>(value: L, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut values = [0.0_f32; MAX_WIDTH];
    value.store(&mut values);
    f.debug_list().entries(&values[..L::WIDTH]).finish()
}

/// Implements the operators of a vector type that wraps a native register in
/// its only field, from the intrinsics that add, subtract, multiply, divide,
/// xor and broadcast.
///
/// The type must only be used where the intrinsics are available.
macro_rules! impl_operators {
    ($type:ident, $add:path, $sub:path, $mul:path, $div:path, $xor:path, $set1:path) => {
        impl std::ops::Add for $type {
            type Output = Self;

            /// Adds lane by lane.
            #[inline(always)]
            #[allow(unused_unsafe, reason = "some intrinsics are safe to call where the enabled target features cover them")]
            fn add(self, other: Self) -> Self {
                Self(unsafe { $add(self.0, other.0) })
            }
        }

        impl std::ops::Sub for $type {
            type Output = Self;

            /// Subtracts lane by lane.
            #[inline(always)]
            #[allow(unused_unsafe, reason = "some intrinsics are safe to call where the enabled target features cover them")]
            fn sub(self, other: Self) -> Self {
                Self(unsafe { $sub(self.0, other.0) })
            }
        }

        impl std::ops::Mul for $type {
            type Output = Self;

            /// Multiplies lane by lane.
            #[inline(always)]
            #[allow(unused_unsafe, reason = "some intrinsics are safe to call where the enabled target features cover them")]
            fn mul(self, other: Self) -> Self {
                Self(unsafe { $mul(self.0, other.0) })
            }
        }

        impl std::ops::Div for $type {
            type Output = Self;

            /// Divides lane by lane.
            #[inline(always)]
            #[allow(unused_unsafe, reason = "some intrinsics are safe to call where the enabled target features cover them")]
            fn div(self, other: Self) -> Self {
                Self(unsafe { $div(self.0, other.0) })
            }
        }

        impl std::ops::Neg for $type {
            type Output = Self;

            /// Flips the sign bit of every lane, which turns zero into negative
            /// zero like the scalar negation.
            #[inline(always)]
            #[allow(unused_unsafe, reason = "some intrinsics are safe to call where the enabled target features cover them")]
            fn neg(self) -> Self {
                Self(unsafe { $xor(self.0, $set1(-0.0)) })
            }
        }

        impl std::fmt::Debug for $type {
            /// Lists the lanes.
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                crate::lane::write_list(*self, f)
            }
        }
    };
}

pub(crate) use impl_operators;
