//! Constructing the behaviours of a realization: creating them from the
//! registered factories, applying their authored properties and references and
//! validating them as a batch.

use voxel_document::{EntityReference, Guid, PropertyType};
use voxel_scene::{Entry, SlotId};
use voxel_slot::Handle;
use voxel_stage::{Realization, RealizedBehavior};

use super::Hosting;
use crate::behavior::Behavior;
use crate::error::EngineError;
use crate::runtime::BehaviorSlot;

/// A behaviour made from the record it implements.
struct Made<'r> {
    /// The behaviour.
    behavior: Box<dyn Behavior>,
    /// The record it was made from.
    source: &'r RealizedBehavior,
}

impl Hosting<'_, '_> {
    /// The entity a reference names, looked up in the realization it was
    /// authored in first and then in the loaded scene's.
    fn resolve(
        &self,
        local: &Realization,
        context: &[Guid],
        reference: &EntityReference,
    ) -> Handle {
        local
            .resolve_entity_reference(context, reference)
            .or_else(|| {
                self.runtime
                    .realization
                    .resolve_entity_reference(context, reference)
            })
            .unwrap_or_default()
    }

    /// Creates the behaviours of the records a realization left to behaviours.
    /// A type with no factory is recorded as a diagnostic.
    fn make<'r>(&mut self, local: &'r Realization) -> Vec<Made<'r>> {
        let mut made = Vec::new();
        for source in &local.behaviors {
            let Some(factory) = self.runtime.registry.factory(&source.record.kind) else {
                self.runtime
                    .diagnostics
                    .push(format!("no factory for behaviour {}", source.record.kind));
                continue;
            };
            made.push(Made {
                behavior: factory(),
                source,
            });
        }
        made
    }

    /// Adds the made behaviours to the bookkeeping and to the runtime in the
    /// execution order the bookkeeping decided, and answers each with its id.
    fn enroll<'r>(&mut self, made: Vec<Made<'r>>) -> Vec<(SlotId, &'r RealizedBehavior)> {
        let entries: Vec<Entry> = made
            .iter()
            .map(|entry| Entry {
                entity: entry.source.handle,
                component: (entry.source.record.id.high, entry.source.record.id.low),
                kind: entry.source.record.kind.clone(),
                enabled: entry.source.record.enabled,
            })
            .collect();
        let ids = self.book.borrow_mut().add(&entries);
        let mut ordered: Vec<(SlotId, Made<'r>)> = ids.into_iter().zip(made).collect();
        ordered.sort_by_key(|(id, _)| *id);
        let mut enrolled = Vec::with_capacity(ordered.len());
        for (id, entry) in ordered {
            self.runtime.behaviors.push(BehaviorSlot {
                id,
                entity: entry.source.handle,
                component: entry.source.record.id,
                enabled: entry.source.record.enabled,
                active: false,
                dropped: false,
                behavior: Some(entry.behavior),
            });
            enrolled.push((id, entry.source));
        }
        enrolled
    }

    /// Hands a behaviour the authored properties of its record: references
    /// resolved to entities, everything else as values. A reference that does not
    /// resolve is recorded as a diagnostic.
    fn apply_properties(
        &mut self,
        local: &Realization,
        id: SlotId,
        source: &RealizedBehavior,
    ) -> Result<(), EngineError> {
        let kind = &source.record.kind;
        for entry in &source.record.properties {
            let key = entry.key.as_str();
            let value = &entry.value;
            let applied = match value.kind {
                PropertyType::EntityRef => {
                    let target = self.resolve(local, &source.instances, &value.entity);
                    if !target.is_valid() && value.entity.entity.valid() {
                        self.runtime
                            .diagnostics
                            .push(format!("unresolved entity reference {key} on {kind}"));
                    }
                    self.invoke(id, None, |behavior, context| {
                        behavior.apply_entity(context, key, target)
                    })
                }
                PropertyType::ComponentRef => {
                    let target = self.resolve(local, &source.instances, &value.entity);
                    if !target.is_valid() && value.entity.entity.valid() {
                        self.runtime
                            .diagnostics
                            .push(format!("unresolved component reference {key} on {kind}"));
                    }
                    self.invoke(id, None, |behavior, context| {
                        behavior.apply_component(context, key, target, value.component)
                    })
                }
                _ => self.invoke(id, None, |behavior, context| {
                    behavior.apply_property(context, key, value)
                }),
            };
            applied.map_err(|failed| EngineError::new(failed.message.unwrap_or_default()))?;
        }
        Ok(())
    }

    /// Constructs the behaviours of a realization, applies their authored
    /// properties and validates them. Answers the id of the first behaviour
    /// added, or the largest id when none was.
    ///
    /// # Errors
    ///
    /// When a behaviour rejects its authored data or a callback fails.
    pub(super) fn construct_batch(&mut self, local: &Realization) -> Result<SlotId, EngineError> {
        let made = self.make(local);
        let first = self.runtime.behaviors.len();
        let enrolled = self.enroll(made);
        for (id, source) in &enrolled {
            self.apply_properties(local, *id, source)?;
        }
        for (id, source) in &enrolled {
            self.invoke(*id, None, |behavior, context| behavior.validate(context))
                .map_err(|failed| {
                    EngineError::new(format!(
                        "{} rejected its authored data: {}",
                        source.record.kind,
                        failed.message.unwrap_or_default()
                    ))
                })?;
        }
        Ok(self
            .runtime
            .behaviors
            .get(first)
            .map_or(SlotId::MAX, |slot| slot.id))
    }
}
