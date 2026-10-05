//! The width the solver bundles contacts to, the CPU check that chooses it and
//! the entry point that runs eight lane bundles with AVX2.
//!
//! `simd_lanes` of zero means automatic: eight lanes when the CPU has AVX2,
//! else four. Four selects four lanes and eight selects eight when the CPU has
//! AVX2 and four otherwise, as the C++ solver does. One selects the scalar
//! kernels for every colour, which the C++ solver has no counterpart of; it
//! exists to check that the wide kernels give the scalar bits. The four lane
//! bundles use SSE2 on x86-64, which every such CPU has, and arrays elsewhere.
//! The eight lane bundles use AVX2 on x86-64 and arrays elsewhere, where they
//! are never selected.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

#[cfg(not(target_arch = "x86_64"))]
use crate::lane;
use crate::solver;
use crate::solver::{BodyStates, ContactConstraint, StageKind, run_constraint_kind};

#[cfg(target_arch = "x86_64")]
use crate::lane::{F32x4, F32x8};

/// Lane type of the four lane bundles.
#[cfg(target_arch = "x86_64")]
pub type Lane4 = F32x4;

/// Lane type of the four lane bundles.
#[cfg(not(target_arch = "x86_64"))]
pub type Lane4 = lane::Array<4>;

/// Lane type of the eight lane bundles; only run through [`run_wide8`].
#[cfg(target_arch = "x86_64")]
pub type Lane8 = F32x8;

/// Lane type of the eight lane bundles; only run through [`run_wide8`].
#[cfg(not(target_arch = "x86_64"))]
pub type Lane8 = lane::Array<8>;

/// A bundle of four contacts.
pub type Bundle4 = ContactConstraint<Lane4, 4>;

/// A bundle of eight contacts.
pub type Bundle8 = ContactConstraint<Lane8, 8>;

/// How the contacts of the colours are grouped for solving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LaneWidth {
    /// One contact at a time, through the scalar kernels.
    Scalar,
    /// Bundles of four contacts, the width before any solve has chosen.
    #[default]
    Wide4,
    /// Bundles of eight contacts, which requires AVX2 on x86-64.
    Wide8,
}

impl LaneWidth {
    /// Chooses the width from the `simd_lanes` preference and the CPU.
    pub fn select(preference: u32) -> Self {
        if preference == 1 {
            return Self::Scalar;
        }
        let wanted = if preference == 0 { 8 } else { preference };
        if wanted >= 8 && wide8_supported() {
            Self::Wide8
        } else {
            Self::Wide4
        }
    }

    /// Returns the number of contacts in a bundle.
    pub fn lanes(self) -> usize {
        match self {
            Self::Scalar => 1,
            Self::Wide4 => 4,
            Self::Wide8 => 8,
        }
    }
}

/// Reports whether the eight lane kernels can run on this CPU.
#[cfg(target_arch = "x86_64")]
pub(crate) fn wide8_supported() -> bool {
    std::arch::is_x86_feature_detected!("avx2")
}

/// Reports whether the eight lane kernels can run on this CPU.
#[cfg(not(target_arch = "x86_64"))]
pub(crate) fn wide8_supported() -> bool {
    false
}

/// Runs one constraint stage kind over eight lane bundles with AVX2 enabled.
///
/// # Safety
///
/// The CPU must support AVX2, which [`wide8_supported`] reports.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn run_wide8(
    kind: StageKind,
    bundles: &mut [Bundle8],
    states: &BodyStates,
    context: &solver::Context,
) {
    run_constraint_kind(kind, bundles, states, context);
}

/// Runs one constraint stage kind over eight lane bundles.
///
/// # Safety
///
/// Always sound on this target; the signature matches the x86-64 one.
#[cfg(not(target_arch = "x86_64"))]
pub(crate) unsafe fn run_wide8(
    kind: StageKind,
    bundles: &mut [Bundle8],
    states: &BodyStates,
    context: &solver::Context,
) {
    run_constraint_kind(kind, bundles, states, context);
}
