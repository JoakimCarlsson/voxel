//! The stage the editor previews and how it follows the current document: a
//! rebuild when the document or the project changes, a single node synced while
//! one is dragged, and the environment of the preview.

use voxel_authoring::document::DocumentKind;
use voxel_stage::{Context, Preview, Stage, apply_preview_environment};

use crate::app::context::EditorContext;

/// The stage, the realization of the current document on it, and which
/// document that is.
pub struct PreviewSession {
    /// The live scene.
    pub stage: Stage,
    /// The current document realized on the stage.
    pub preview: Preview,
    /// The index of the document last realized.
    previewed: Option<usize>,
}

impl Default for PreviewSession {
    /// An empty stage with nothing realized.
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewSession {
    /// An empty stage with nothing realized. Its audio never autoplays, because
    /// nothing in the editor advances the audio world.
    pub fn new() -> Self {
        let mut stage = Stage::new();
        stage.set_audio_autoplay(false);
        Self {
            stage,
            preview: Preview::new(),
            previewed: None,
        }
    }

    /// Brings the stage in step with the current document: sets the
    /// environment, rebuilds when the document or the project changed, and
    /// otherwise syncs the node a drag edited. Failures go to the console.
    pub fn sync(&mut self, context: &mut EditorContext) {
        let EditorContext {
            documents,
            registry,
            assets,
            console,
            settings,
            preview_stale,
            ..
        } = context;
        if std::mem::take(preview_stale) {
            self.previewed = None;
        }
        let current = documents.current_index();
        let document = documents.current_mut();
        let authored = document
            .as_deref()
            .filter(|value| settings.scene_lighting && value.kind() == DocumentKind::Scene)
            .map(|value| &value.settings().environment);
        apply_preview_environment(&mut self.stage, authored);
        let Some(document) = document else {
            self.preview.clear(&mut self.stage);
            self.previewed = None;
            return;
        };
        let Some(library) = assets.library_mut() else {
            return;
        };
        let mut adapter_context = Context {
            assets: library,
            registry,
        };
        if self.previewed != Some(current) {
            self.previewed = Some(current);
            self.preview.rebuild(
                &mut self.stage,
                &mut adapter_context,
                document.content(),
                document.title(),
            );
            if !self.preview.error().is_empty() {
                console.error(self.preview.error());
            }
            let _ = document.take_change();
            let _ = document.take_focus();
            return;
        }
        let change = document.take_change();
        let node = document.take_focus();
        match change {
            voxel_authoring::document::DocumentChange::Structure => {
                self.preview.rebuild(
                    &mut self.stage,
                    &mut adapter_context,
                    document.content(),
                    document.title(),
                );
                if !self.preview.error().is_empty() {
                    console.error(self.preview.error());
                }
            }
            voxel_authoring::document::DocumentChange::Node if node.valid() => {
                if let Err(problem) = self.preview.sync_node(
                    &mut self.stage,
                    &mut adapter_context,
                    document.content(),
                    node,
                ) {
                    console.error(problem.to_string());
                }
            }
            voxel_authoring::document::DocumentChange::Node => {
                self.preview.rebuild(
                    &mut self.stage,
                    &mut adapter_context,
                    document.content(),
                    document.title(),
                );
            }
            voxel_authoring::document::DocumentChange::None => {}
        }
    }

    /// Why the latest rebuild failed; empty when it did not.
    pub fn error(&self) -> &str {
        self.preview.error()
    }

    /// Steps the particles of the stage.
    pub fn advance(&mut self, delta_seconds: f32) {
        self.stage.advance_particles(delta_seconds);
    }
}

#[cfg(test)]
mod tests {
    use voxel_authoring::document::{Command, DocumentKind, make_entity};
    use voxel_document::Guid;

    use super::*;
    use crate::app::assets::typed_library;

    /// A context with a typed library and one empty scene.
    fn context() -> EditorContext {
        let mut context = EditorContext::with_asset_factory(typed_library);
        context.documents.create(DocumentKind::Scene);
        context
    }

    /// Adds an entity to the current document as one undo entry.
    fn add_entity(context: &mut EditorContext, name: &str) -> Guid {
        let document = context.documents.current_mut().expect("document");
        let entity = make_entity(name);
        let id = entity.id;
        let mut next = document.state().clone();
        next.content.entities.push(entity);
        document.apply(Command::replace_state(next, "Add", id));
        id
    }

    /// The first sync realizes the document; a structural edit rebuilds it.
    #[test]
    fn realizes_and_rebuilds() {
        let mut context = context();
        let mut session = PreviewSession::new();
        session.sync(&mut context);
        assert!(session.preview.built());
        let id = add_entity(&mut context, "Thing");
        assert!(session.preview.entity_for(id).is_none());
        session.sync(&mut context);
        assert!(session.preview.entity_for(id).is_some());
        assert!(session.error().is_empty());
    }

    /// Closing the last document clears the preview.
    #[test]
    fn closing_clears_the_preview() {
        let mut context = context();
        let mut session = PreviewSession::new();
        session.sync(&mut context);
        context.close_current_document();
        session.sync(&mut context);
        assert!(!session.preview.built());
    }

    /// A stale preview rebuilds even without a document change.
    #[test]
    fn stale_flag_forces_a_rebuild() {
        let mut context = context();
        let id = add_entity(&mut context, "Thing");
        let mut session = PreviewSession::new();
        session.sync(&mut context);
        let first = session.preview.entity_for(id);
        context.preview_stale = true;
        session.sync(&mut context);
        assert!(session.preview.entity_for(id).is_some());
        assert_ne!(first, session.preview.entity_for(id));
    }
}
