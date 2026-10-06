//! The voxel editor: panels, viewport, subsystems and the application on `voxel_gui`.
//!
//! Modules:
//!
//! - `app`: the application (`editor`), its messages, state, layout, host loop and
//!   command line, with the actions, shortcuts, settings and project workflows
//! - `panels`: the panel registry and the hierarchy, inspector, project, console,
//!   profiler and animation panels
//! - `preview`: document to stage, authoring camera and bounds
//! - `viewport`: the scene and game views, picking and the transform gizmo
//! - `run`: launching and building the game as a separate process
//! - `subsystems`: one folder per engine subsystem being authored

#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "tests fail by panicking"
    )
)]

pub mod app;
pub mod panels;
pub mod preview;
pub mod run;
pub mod subsystems;
pub mod viewport;

#[cfg(test)]
mod testing;
