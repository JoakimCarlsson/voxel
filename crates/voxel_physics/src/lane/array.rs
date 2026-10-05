//! A portable lane vector backed by an array, the four lane type of targets
//! without SSE2, and the staging area where bundles are packed.

use std::array::from_fn;
use std::ops::{Add, Div, Mul, Neg, Sub};

use crate::lane::Lane;

/// `N` floats processed one after the other, with the semantics of the
/// hardware vectors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Array<const N: usize>(pub [f32; N]);

impl<const N: usize> Array<N> {
    /// Applies an operation to each pair of lanes.
    #[inline(always)]
    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        Self(from_fn(|i| f(self.0[i], other.0[i])))
    }

    /// Applies a comparison to each pair of lanes.
    #[inline(always)]
    fn compare(self, other: Self, f: impl Fn(f32, f32) -> bool) -> [bool; N] {
        from_fn(|i| f(self.0[i], other.0[i]))
    }
}

impl<const N: usize> Default for Array<N> {
    /// Returns zeros.
    fn default() -> Self {
        Self([0.0; N])
    }
}

impl<const N: usize> Add for Array<N> {
    type Output = Self;

    /// Adds lane by lane.
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        self.zip(other, |a, b| a + b)
    }
}

impl<const N: usize> Sub for Array<N> {
    type Output = Self;

    /// Subtracts lane by lane.
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        self.zip(other, |a, b| a - b)
    }
}

impl<const N: usize> Mul for Array<N> {
    type Output = Self;

    /// Multiplies lane by lane.
    #[inline(always)]
    fn mul(self, other: Self) -> Self {
        self.zip(other, |a, b| a * b)
    }
}

impl<const N: usize> Div for Array<N> {
    type Output = Self;

    /// Divides lane by lane.
    #[inline(always)]
    fn div(self, other: Self) -> Self {
        self.zip(other, |a, b| a / b)
    }
}

impl<const N: usize> Neg for Array<N> {
    type Output = Self;

    /// Negates every lane.
    #[inline(always)]
    fn neg(self) -> Self {
        Self(from_fn(|i| -self.0[i]))
    }
}

impl<const N: usize> Lane for Array<N> {
    const WIDTH: usize = N;

    type Mask = [bool; N];

    /// Sets every lane to the value.
    #[inline(always)]
    fn splat(value: f32) -> Self {
        Self([value; N])
    }

    /// Reads the first `N` values.
    #[inline(always)]
    fn load(values: &[f32]) -> Self {
        Self(from_fn(|i| values[i]))
    }

    /// Writes the lanes to the first `N` slots.
    #[inline(always)]
    fn store(self, out: &mut [f32]) {
        out[..N].copy_from_slice(&self.0);
    }

    /// Compares with `>` per lane.
    #[inline(always)]
    fn greater(self, other: Self) -> [bool; N] {
        self.compare(other, |a, b| a > b)
    }

    /// Compares with `<` per lane.
    #[inline(always)]
    fn less(self, other: Self) -> [bool; N] {
        self.compare(other, |a, b| a < b)
    }

    /// Compares with `<=` per lane.
    #[inline(always)]
    fn less_equal(self, other: Self) -> [bool; N] {
        self.compare(other, |a, b| a <= b)
    }

    /// Compares with `!=` per lane.
    #[inline(always)]
    fn not_equal(self, other: Self) -> [bool; N] {
        self.compare(other, |a, b| a != b)
    }

    /// Combines the masks with `&&` per lane.
    #[inline(always)]
    fn both(a: [bool; N], b: [bool; N]) -> [bool; N] {
        from_fn(|i| a[i] && b[i])
    }

    /// Tests whether any lane is set.
    #[inline(always)]
    fn any(mask: [bool; N]) -> bool {
        mask.iter().any(|&lane| lane)
    }

    /// Chooses per lane by the mask.
    #[inline(always)]
    fn select(mask: [bool; N], yes: Self, no: Self) -> Self {
        Self(from_fn(|i| if mask[i] { yes.0[i] } else { no.0[i] }))
    }

    /// Takes the square root of every lane.
    #[inline(always)]
    fn square_root(self) -> Self {
        Self(from_fn(|i| self.0[i].sqrt()))
    }

    /// Takes `a > b ? a : b` per lane.
    #[inline(always)]
    fn maximum(self, other: Self) -> Self {
        self.zip(other, |a, b| if a > b { a } else { b })
    }

    /// Takes `a < b ? a : b` per lane.
    #[inline(always)]
    fn minimum(self, other: Self) -> Self {
        self.zip(other, |a, b| if a < b { a } else { b })
    }
}
