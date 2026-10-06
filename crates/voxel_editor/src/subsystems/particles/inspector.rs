//! The inspector of the particle emitter component: the schema rows, the live
//! particle count, and the Edit effect, Restart and Burst buttons.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use voxel_authoring::document::ComponentTarget;
use voxel_document::builtin_schema::PARTICLE_EMITTER;
use voxel_document::{Guid, ParticleEffect};
use voxel_gui::{Interactive, PropertyRow, Styled, button, h_flex, property_span};
use voxel_math::Aabb;
use voxel_stage::props::property_asset;

use super::emitter::{PreviewEmitter, burst_amount, edit_effect_path, inspector_count_row};
use super::panel::{Msg, send};
use crate::app::message::Message;
use crate::app::state::EditorState;
use crate::app::subsystem::InspectorContribution;
use crate::panels::property_table::RowContext;

/// What the inspector reads of the live preview of one emitter component.
#[derive(Clone)]
pub struct LiveEmitter {
    /// The effect the emitter plays, when it loads.
    pub effect: Option<Arc<ParticleEffect>>,
    /// The project path of the effect, empty when it is unset or unindexed.
    pub path: String,
    /// The preview emitter, when the entity has one on the stage.
    pub preview: Option<PreviewEmitter>,
    /// The world bounds of the live particles of a selected emitter.
    pub bounds: Option<Aabb>,
}

thread_local! {
    /// The live emitters of the current document by entity, refreshed every
    /// frame.
    static LIVE: RefCell<HashMap<Guid, LiveEmitter>> = RefCell::new(HashMap::new());
}

/// The live emitter of an entity as of the last frame.
pub fn live_emitter(entity: Guid) -> Option<LiveEmitter> {
    LIVE.with(|live| live.borrow().get(&entity).cloned())
}

/// Reads the live emitters of the current document from the stage.
pub fn refresh_live(state: &mut EditorState) {
    let mut found = HashMap::new();
    let context = &mut state.context;
    if let (Some(document), Some(library)) =
        (context.documents.current(), context.assets.library_mut())
    {
        for entity in &document.content().entities {
            for component in entity
                .components
                .iter()
                .filter(|component| component.kind == PARTICLE_EMITTER)
            {
                let reference = property_asset(component, "effect");
                let path = edit_effect_path(&reference, |reference| {
                    Some(library.index().path_for(reference.asset))
                })
                .to_owned();
                let effect = reference
                    .asset
                    .valid()
                    .then(|| library.particle_effect_of(&reference).ok())
                    .flatten();
                let live = state
                    .session
                    .preview
                    .entity_for(entity.id)
                    .and_then(|handle| state.session.stage.particle_emitter(handle));
                let preview = live.map(|emitter| PreviewEmitter {
                    alive: emitter.alive(),
                    amount_ratio: emitter.amount_ratio(),
                });
                let bounds = live
                    .filter(|_| document.selection().contains(entity.id))
                    .and_then(|emitter| emitter.bounds());
                found.insert(
                    entity.id,
                    LiveEmitter {
                        effect,
                        path,
                        preview,
                        bounds,
                    },
                );
            }
        }
    }
    LIVE.with(|live| *live.borrow_mut() = found);
}

/// Restarts the preview emitter of an entity.
pub fn restart_emitter(state: &mut EditorState, entity: Guid) {
    if let Some(handle) = state.session.preview.entity_for(entity)
        && let Some(emitter) = state.session.stage.particle_emitter_mut(handle)
    {
        emitter.restart();
    }
}

/// Emits a full amount at once from the preview emitter of an entity.
pub fn burst_emitter(state: &mut EditorState, entity: Guid) {
    let amount = burst_amount(live_emitter(entity).and_then(|live| live.effect).as_deref());
    if let Some(handle) = state.session.preview.entity_for(entity)
        && let Some(emitter) = state.session.stage.particle_emitter_mut(handle)
    {
        emitter.burst(amount);
    }
}

/// The inspector of particle emitter components.
pub struct ParticleEmitterInspector;

impl InspectorContribution for ParticleEmitterInspector {
    /// The particle emitter component key.
    fn component_type(&self) -> &str {
        PARTICLE_EMITTER
    }

    /// The schema rows, the live count and the buttons.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let mut rows = cx.component_rows(target);
        let live = live_emitter(target.entity);
        let (label, value) = inspector_count_row(
            live.as_ref().and_then(|live| live.effect.as_deref()),
            live.as_ref().and_then(|live| live.preview),
        );
        rows.push(cx.readonly(label, &value));
        let path = live.map(|live| live.path).unwrap_or_default();
        let entity = target.entity;
        rows.push(property_span(
            h_flex::<Message>()
                .gap(4.0)
                .child(
                    button::<Message>("Edit effect")
                        .disabled(path.is_empty())
                        .on_click(send(Msg::EditEffect(path))),
                )
                .child(button::<Message>("Restart").on_click(send(Msg::RestartEmitter(entity))))
                .child(
                    button::<Message>("Burst")
                        .tooltip("Emit a full amount at once in the viewport")
                        .on_click(send(Msg::BurstEmitter(entity))),
                ),
        ));
        rows
    }
}
