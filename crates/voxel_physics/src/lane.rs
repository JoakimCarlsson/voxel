//! The lane abstraction of the solver kernels and its implementations: the
//! portable array lane and the SSE2 and AVX2 vectors of x86-64.

mod array;
#[cfg(target_arch = "x86_64")]
mod avx2;
mod interface;
#[cfg(target_arch = "x86_64")]
mod sse2;

pub(crate) use array::Array;
#[cfg(target_arch = "x86_64")]
pub(crate) use avx2::F32x8;
pub use interface::{Lane, MAX_WIDTH};
pub(crate) use interface::{impl_operators, write_list};
#[cfg(target_arch = "x86_64")]
pub(crate) use sse2::F32x4;
