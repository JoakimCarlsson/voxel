//! Tests of the stage: realization, scene operations, bounds, interface
//! controls and the render frame.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests assert by panicking"
)]

mod blueprint;
mod bounds;
mod fixtures;
mod frame;
mod realization;
mod scene;
mod ui;
mod voxel_physics;
