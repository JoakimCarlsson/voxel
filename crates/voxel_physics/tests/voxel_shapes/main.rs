//! Tests of voxel shapes: their collision data, the voxel narrowphase and
//! casts, and bodies of voxels in a stepped world.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests assert by panicking"
)]

mod bodies;
mod casts;
mod data;
mod narrowphase;
mod sleeping;
mod support;
