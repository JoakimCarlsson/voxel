//! The per-frame work of the audio subsystem: serving the panel's requests and
//! keeping the preview mixer in step with the editor, ducked while the game
//! runs.

use std::rc::Rc;

use super::gizmos::{ListenerGizmo, SourceGizmo, ZoneGizmo};
use super::inspector::{ListenerInspector, SourceInspector, ZoneInspector};
use super::panel::{panel_entry, serve_requests};
use super::preview::with_audio_preview;
use crate::app::context::EditorContext;
use crate::app::subsystem::{FrameContribution, FrameInfo, SubsystemRegistry};

/// Keeps the audio preview mixer in step with the editor frame, project and
/// open document.
pub struct AudioFrame;

impl FrameContribution for AudioFrame {
    /// Serves requests, ducks the preview while the game runs and advances the
    /// mixer.
    fn update(&mut self, context: &mut EditorContext, frame: &FrameInfo) {
        serve_requests(context);
        let running = context.launcher.running();
        with_audio_preview(|preview| preview.frame(running, frame.delta_seconds));
    }

    /// Releases the preview audio world when the project changes.
    fn project_changed(&mut self, _context: &mut EditorContext) {
        with_audio_preview(|preview| preview.project_changed());
    }

    /// Stops preview playback when a document closes.
    fn document_closed(&mut self, _context: &mut EditorContext) {
        with_audio_preview(|preview| preview.document_closed());
    }
}

/// Registers the audio subsystem: the resource panel, the gizmos and the
/// frame work.
pub fn register(registry: &mut SubsystemRegistry) {
    registry.add_gizmo(Rc::new(SourceGizmo));
    registry.add_gizmo(Rc::new(ListenerGizmo));
    registry.add_gizmo(Rc::new(ZoneGizmo));
    registry.add_inspector(Box::new(SourceInspector));
    registry.add_inspector(Box::new(ListenerInspector));
    registry.add_inspector(Box::new(ZoneInspector));
    registry.add_panel(panel_entry());
    registry.add_frame(Box::new(AudioFrame));
}

#[cfg(test)]
mod tests {
    use crate::app::tests::editor_state;
    use crate::panels::open_request::{OpenRequest, request, take_requests};

    /// Requests of every kind queued together are all served by one round of
    /// the editor's tick, whatever the order of the subsystems.
    #[test]
    fn one_tick_serves_every_kind_of_request() {
        let mut state = editor_state();
        let _ = take_requests();
        request(OpenRequest::Animation("anims/swing.anim".to_owned()));
        request(OpenRequest::Particles("fx/spark.particles".to_owned()));
        request(OpenRequest::AudioResource("audio/steps.audio".to_owned()));
        let facts = state.frame;
        state.subsystems.update_frame(&mut state.context, &facts);
        crate::subsystems::animation::panel::tick(&mut state);
        crate::subsystems::particles::tick(&mut state);
        assert!(take_requests().is_empty());
        assert_eq!(state.animation.request.requested(), "");
        assert!(crate::subsystems::audio::panel::with_editor(|editor| {
            editor.visible()
        }));
        crate::subsystems::audio::panel::with_editor(|editor| editor.set_visible(false));
    }
}
