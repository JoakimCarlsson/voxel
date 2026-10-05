//! The eight lane vector of x86-64, on AVX registers.
//!
//! The type may only be created and used once the CPU is known to have AVX2,
//! which the width selection of the `solver::lanes` module checks before it
//! picks eight lanes. The kernels run through the `target_feature` entry point
//! of that module, and the functions are `#[inline(always)]` so that they are
//! compiled inside it, with the feature on; the packing of the bundles runs
//! outside it, where the same instructions are plain calls. No fused multiply-add is used and the `fma` feature is
//! never enabled.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "AVX2 intrinsics, called only after the width is selected by a runtime feature check"
)]

use std::arch::x86_64::{
    __m256, _CMP_GT_OQ, _CMP_LE_OQ, _CMP_LT_OQ, _CMP_NEQ_UQ, _mm256_add_ps, _mm256_and_ps,
    _mm256_blendv_ps, _mm256_cmp_ps, _mm256_div_ps, _mm256_loadu_ps, _mm256_max_ps, _mm256_min_ps,
    _mm256_movemask_ps, _mm256_mul_ps, _mm256_set1_ps, _mm256_setzero_ps, _mm256_sqrt_ps,
    _mm256_storeu_ps, _mm256_sub_ps, _mm256_xor_ps,
};

use crate::lane::{Lane, impl_operators};

/// Eight floats in one AVX register. Use only with AVX2 enabled.
#[derive(Clone, Copy)]
pub struct F32x8(__m256);

impl_operators!(
    F32x8,
    _mm256_add_ps,
    _mm256_sub_ps,
    _mm256_mul_ps,
    _mm256_div_ps,
    _mm256_xor_ps,
    _mm256_set1_ps
);

impl Default for F32x8 {
    /// Returns zeros.
    #[inline(always)]
    fn default() -> Self {
        Self(unsafe { _mm256_setzero_ps() })
    }
}

impl Lane for F32x8 {
    const WIDTH: usize = 8;

    type Mask = __m256;

    /// Sets every lane to the value.
    #[inline(always)]
    fn splat(value: f32) -> Self {
        Self(unsafe { _mm256_set1_ps(value) })
    }

    /// Reads the first eight values.
    #[inline(always)]
    fn load(values: &[f32]) -> Self {
        assert!(values.len() >= Self::WIDTH);
        Self(unsafe { _mm256_loadu_ps(values.as_ptr()) })
    }

    /// Writes the lanes to the first eight slots.
    #[inline(always)]
    fn store(self, out: &mut [f32]) {
        assert!(out.len() >= Self::WIDTH);
        unsafe { _mm256_storeu_ps(out.as_mut_ptr(), self.0) };
    }

    /// Compares with `>`, false for NaN.
    #[inline(always)]
    fn greater(self, other: Self) -> __m256 {
        unsafe { _mm256_cmp_ps::<_CMP_GT_OQ>(self.0, other.0) }
    }

    /// Compares with `<`, false for NaN.
    #[inline(always)]
    fn less(self, other: Self) -> __m256 {
        unsafe { _mm256_cmp_ps::<_CMP_LT_OQ>(self.0, other.0) }
    }

    /// Compares with `<=`, false for NaN.
    #[inline(always)]
    fn less_equal(self, other: Self) -> __m256 {
        unsafe { _mm256_cmp_ps::<_CMP_LE_OQ>(self.0, other.0) }
    }

    /// Compares with `!=`, true for NaN.
    #[inline(always)]
    fn not_equal(self, other: Self) -> __m256 {
        unsafe { _mm256_cmp_ps::<_CMP_NEQ_UQ>(self.0, other.0) }
    }

    /// Combines the masks with a bitwise and.
    #[inline(always)]
    fn both(a: __m256, b: __m256) -> __m256 {
        unsafe { _mm256_and_ps(a, b) }
    }

    /// Tests whether any lane of the mask is set.
    #[inline(always)]
    fn any(mask: __m256) -> bool {
        unsafe { _mm256_movemask_ps(mask) != 0 }
    }

    /// Blends by the mask: `yes` where its sign bit is set, `no` elsewhere.
    #[inline(always)]
    fn select(mask: __m256, yes: Self, no: Self) -> Self {
        Self(unsafe { _mm256_blendv_ps(no.0, yes.0, mask) })
    }

    /// Takes the square root of every lane, correctly rounded.
    #[inline(always)]
    fn square_root(self) -> Self {
        Self(unsafe { _mm256_sqrt_ps(self.0) })
    }

    /// Takes `a > b ? a : b`, which is what `vmaxps` computes.
    #[inline(always)]
    fn maximum(self, other: Self) -> Self {
        Self(unsafe { _mm256_max_ps(self.0, other.0) })
    }

    /// Takes `a < b ? a : b`, which is what `vminps` computes.
    #[inline(always)]
    fn minimum(self, other: Self) -> Self {
        Self(unsafe { _mm256_min_ps(self.0, other.0) })
    }
}
