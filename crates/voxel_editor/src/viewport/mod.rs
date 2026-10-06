//! The viewport module of the editor: the centre area, navigation, picking, the
//! game view fit and the transform gizmo.

pub mod centre;
pub mod game_view;
pub mod gizmo_draw;
pub mod grid;
pub mod input;
pub mod picking;
pub mod recorder;
pub mod stack;
pub mod target;

pub mod transform_gizmo;
pub mod ui;

pub use centre::{
    CentreView, FrameFacts, GizmoContributor, GizmoScene, SceneAccess, Viewport, ViewportView,
};

#[cfg(test)]
mod tests;
