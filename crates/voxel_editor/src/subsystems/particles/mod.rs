//! The particles subsystem of the editor: the Particle Effect panel's logic,
//! the curve and gradient edit math, the parameter and section tables, and the
//! emitter component's gizmo and inspector rules.

pub mod curve_widget;
pub mod edit;
pub mod effect;
pub mod emitter;
pub mod gizmo;
pub mod gradient_widget;
pub mod inspector;
pub mod panel;
pub mod panel_state;
pub mod rows;
pub mod table;

pub use edit::{
    CurveCanvas, CurvePreset, CurveRange, GradientMove, ScreenPoint, apply_curve_preset,
    clear_curve, erase_curve_point, erase_gradient_stop, insert_curve_point, insert_gradient_stop,
    move_curve_point, move_gradient_stop, nearest_stop, sample_curve, sample_gradient,
    set_curve_smooth,
};
pub use effect::{
    EffectHost, PanelBody, ParticleEffectEditor, PreviewCount, field_count, load_effect,
    save_effect,
};
pub use emitter::{EmitterGizmo, GizmoSink, draw_emitter, draw_shape};
pub use panel_state::{close_effect, open_effect};
pub use table::{ParameterId, ParameterRow, Section, visible_sections};

use crate::app::context::EditorContext;
use crate::app::subsystem::{FrameContribution, FrameInfo, SubsystemRegistry};

/// Forgets the open effect when another project opens.
struct EffectLifetime;

impl FrameContribution for EffectLifetime {
    /// Nothing to do each frame.
    fn update(&mut self, _context: &mut EditorContext, _frame: &FrameInfo) {}

    /// Closes the open effect, which belongs to the previous project.
    fn project_changed(&mut self, context: &mut EditorContext) {
        if panel_state::with_panel(|panel| panel.revision) != context.project_revision {
            close_effect();
        }
    }
}

/// Registers the Particle Effect panel and the emitter gizmo and frame hooks.
pub fn register(registry: &mut SubsystemRegistry) {
    gizmo::register(registry);
    registry.add_inspector(Box::new(inspector::ParticleEmitterInspector));
    registry.add_panel(panel::entry());
    registry.add_frame(Box::new(EffectLifetime));
}

/// The per-frame work of the subsystem: serves the requests to open an
/// effect and refreshes what the emitter inspector shows.
pub fn tick(state: &mut crate::app::state::EditorState) {
    use crate::panels::open_request::{OpenRequest, request, take_requests};
    for queued in take_requests() {
        match queued {
            OpenRequest::Particles(path) => open_effect(state, &path),
            other => request(other),
        }
    }
    inspector::refresh_live(state);
}
