//! The four lane vector of x86-64, on SSE2 registers, which every x86-64 CPU
//! has. No fused multiply-add is used.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "SSE2 intrinsics, which are baseline on x86-64"
)]

use std::arch::x86_64::{
    __m128, _mm_add_ps, _mm_and_ps, _mm_andnot_ps, _mm_cmpgt_ps, _mm_cmple_ps, _mm_cmplt_ps,
    _mm_cmpneq_ps, _mm_div_ps, _mm_loadu_ps, _mm_max_ps, _mm_min_ps, _mm_movemask_ps, _mm_mul_ps,
    _mm_or_ps, _mm_set1_ps, _mm_setzero_ps, _mm_sqrt_ps, _mm_storeu_ps, _mm_sub_ps, _mm_xor_ps,
};

use crate::lane::{Lane, impl_operators};

/// Four floats in one SSE2 register.
#[derive(Clone, Copy)]
pub struct F32x4(__m128);

impl_operators!(
    F32x4,
    _mm_add_ps,
    _mm_sub_ps,
    _mm_mul_ps,
    _mm_div_ps,
    _mm_xor_ps,
    _mm_set1_ps
);

impl Default for F32x4 {
    /// Returns zeros.
    #[inline(always)]
    fn default() -> Self {
        Self(unsafe { _mm_setzero_ps() })
    }
}

impl Lane for F32x4 {
    const WIDTH: usize = 4;

    type Mask = __m128;

    /// Sets every lane to the value.
    #[inline(always)]
    fn splat(value: f32) -> Self {
        Self(unsafe { _mm_set1_ps(value) })
    }

    /// Reads the first four values.
    #[inline(always)]
    fn load(values: &[f32]) -> Self {
        assert!(values.len() >= Self::WIDTH);
        Self(unsafe { _mm_loadu_ps(values.as_ptr()) })
    }

    /// Writes the lanes to the first four slots.
    #[inline(always)]
    fn store(self, out: &mut [f32]) {
        assert!(out.len() >= Self::WIDTH);
        unsafe { _mm_storeu_ps(out.as_mut_ptr(), self.0) };
    }

    /// Compares with `>`, false for NaN.
    #[inline(always)]
    fn greater(self, other: Self) -> __m128 {
        unsafe { _mm_cmpgt_ps(self.0, other.0) }
    }

    /// Compares with `<`, false for NaN.
    #[inline(always)]
    fn less(self, other: Self) -> __m128 {
        unsafe { _mm_cmplt_ps(self.0, other.0) }
    }

    /// Compares with `<=`, false for NaN.
    #[inline(always)]
    fn less_equal(self, other: Self) -> __m128 {
        unsafe { _mm_cmple_ps(self.0, other.0) }
    }

    /// Compares with `!=`, true for NaN.
    #[inline(always)]
    fn not_equal(self, other: Self) -> __m128 {
        unsafe { _mm_cmpneq_ps(self.0, other.0) }
    }

    /// Combines the masks with a bitwise and.
    #[inline(always)]
    fn both(a: __m128, b: __m128) -> __m128 {
        unsafe { _mm_and_ps(a, b) }
    }

    /// Tests whether any lane of the mask is set.
    #[inline(always)]
    fn any(mask: __m128) -> bool {
        unsafe { _mm_movemask_ps(mask) != 0 }
    }

    /// Blends by the mask with and, and-not and or, which SSE2 has in place of
    /// a blend instruction.
    #[inline(always)]
    fn select(mask: __m128, yes: Self, no: Self) -> Self {
        Self(unsafe { _mm_or_ps(_mm_and_ps(mask, yes.0), _mm_andnot_ps(mask, no.0)) })
    }

    /// Takes the square root of every lane, correctly rounded.
    #[inline(always)]
    fn square_root(self) -> Self {
        Self(unsafe { _mm_sqrt_ps(self.0) })
    }

    /// Takes `a > b ? a : b`, which is what `maxps` computes.
    #[inline(always)]
    fn maximum(self, other: Self) -> Self {
        Self(unsafe { _mm_max_ps(self.0, other.0) })
    }

    /// Takes `a < b ? a : b`, which is what `minps` computes.
    #[inline(always)]
    fn minimum(self, other: Self) -> Self {
        Self(unsafe { _mm_min_ps(self.0, other.0) })
    }
}
