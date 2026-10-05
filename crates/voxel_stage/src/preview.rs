//! A document realized on the stage for previewing, and the environment the
//! preview shows.

use voxel_authoring::document::{Document, DocumentKind};
use voxel_document::{EntityDocument, Guid};
use voxel_math::Aabb;

use crate::adapters::Context;
use crate::bounds;
use crate::environment::editor_environment;
use crate::realize::{
    Realization, default_config, destroy_realization, realize_document, sync_node,
};
use crate::stage::Stage;
use voxel_slot::Handle;

/// Applies the environment a preview shows: the document's own when it is a
/// scene and scene lighting is on, otherwise the editor's.
pub fn apply_preview_environment(
    stage: &mut Stage,
    document: Option<&Document>,
    scene_lighting: bool,
) {
    let authored = document.filter(|value| scene_lighting && value.kind() == DocumentKind::Scene);
    let settings = authored.map_or_else(editor_environment, |value| {
        value.settings().environment.clone()
    });
    stage.environment_mut().apply_settings(&settings);
}

/// One document realized on the stage.
#[derive(Debug, Default)]
pub struct Preview {
    /// What the latest rebuild made.
    realization: Realization,
    /// Why the latest rebuild failed.
    error: String,
    /// Whether the document is realized.
    built: bool,
}

impl Preview {
    /// Creates a preview with nothing realized.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces what is realized with a document. A failure leaves nothing
    /// realized and keeps the reason.
    pub fn rebuild(&mut self, stage: &mut Stage, context: &mut Context<'_>, document: &Document) {
        self.clear(stage);
        self.error.clear();
        let content = document.content();
        if content.entities.is_empty() && content.instances.is_empty() {
            self.built = true;
            return;
        }
        let mut config = default_config();
        config.name = document.title();
        match realize_document(stage, context, content, &config) {
            Ok(realization) => {
                self.realization = realization;
                self.built = true;
            }
            Err(failure) => {
                self.error = failure.message().to_owned();
                self.clear(stage);
            }
        }
    }

    /// Destroys what is realized.
    pub fn clear(&mut self, stage: &mut Stage) {
        if self.realization.root.is_valid() {
            destroy_realization(stage, &self.realization);
        }
        self.realization = Realization::default();
        self.built = false;
    }

    /// Brings the entity of a node in step with its record.
    ///
    /// # Errors
    ///
    /// The reason an adapter failed.
    pub fn sync_node(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        document: &Document,
        node: Guid,
    ) -> Result<(), crate::StageError> {
        sync_node(stage, context, &self.realization, document.content(), node)
    }

    /// The root entity.
    pub const fn root(&self) -> Handle {
        self.realization.root
    }

    /// The entity of a node of the document.
    pub fn entity_for(&self, node: Guid) -> Option<Handle> {
        self.realization.entity_for(node)
    }

    /// The node of the document an entity belongs to.
    pub fn node_for(&self, entity: Handle) -> Option<Guid> {
        self.realization.node_for(entity)
    }

    /// Why the latest rebuild failed; empty when it did not.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Whether the document is realized.
    pub const fn built(&self) -> bool {
        self.built
    }

    /// What is realized.
    pub const fn realization(&self) -> &Realization {
        &self.realization
    }

    /// The box of a node in document space.
    pub fn node_bounds(
        &self,
        context: &mut Context<'_>,
        document: &EntityDocument,
        node: Guid,
    ) -> Option<Aabb> {
        bounds::node_bounds(context.registry, context.assets, document, node)
    }

    /// The box around the whole document.
    pub fn document_bounds(
        &self,
        context: &mut Context<'_>,
        document: &EntityDocument,
    ) -> Option<Aabb> {
        bounds::document_bounds(context.registry, context.assets, document)
    }
}
