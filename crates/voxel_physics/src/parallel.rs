//! Running the phases of the step over blocks on the task pool, and the shared
//! slice that lets the parallel stages write disjoint parts of one slice.
//!
//! The block runners are verbs of [`blocks`] (`blocks::run`, `blocks::map`) and
//! the slice is [`shared::Slice`], so no item repeats its module name.

pub(crate) mod blocks;
pub(crate) mod shared;
