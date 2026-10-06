//! Edits of the components of one entity.

use voxel_document::{ComponentRecord, ComponentSchema, EntityRecord, Guid, SchemaSet};

use crate::document::command::Command;
use crate::document::components::{
    can_add_component, component_dependents, make_component, missing_requirements,
};
use crate::document::document::Document;
use crate::document::kind::{ComponentTarget, DocumentChange};

/// Result of an accepted component add or remove: the edited entity and the
/// component types that changed.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentEdit {
    /// The edited copy of the entity.
    pub entity: EntityRecord,
    /// The component types that were added or removed.
    pub changed: Vec<String>,
}

/// Adds a component and any missing prerequisites to a copy of the entity; the
/// error is the reason the add is not allowed.
pub fn added_component(
    entity: &EntityRecord,
    schema: &ComponentSchema,
    registry: &SchemaSet,
) -> Result<ComponentEdit, String> {
    can_add_component(entity, schema)?;
    let mut edit = ComponentEdit {
        entity: entity.clone(),
        changed: Vec::new(),
    };
    let missing = missing_requirements(entity, schema, registry);
    for required in missing.iter().rev() {
        let prerequisite = registry
            .find(required)
            .ok_or_else(|| format!("required component {required} is unavailable"))?;
        can_add_component(&edit.entity, prerequisite)?;
        edit.entity.components.push(make_component(prerequisite));
        edit.changed.push(required.clone());
    }
    edit.entity.components.push(make_component(schema));
    edit.changed.push(schema.key.clone());
    Ok(edit)
}

/// Removes a component from a copy of the entity, with the components that
/// require it when `with_dependents` is set; the error says the component is
/// missing, not removable or required by others.
pub fn removed_component(
    entity: &EntityRecord,
    component: Guid,
    registry: &SchemaSet,
    with_dependents: bool,
) -> Result<ComponentEdit, String> {
    let mut edit = ComponentEdit {
        entity: entity.clone(),
        changed: Vec::new(),
    };
    let kind = edit
        .entity
        .components
        .iter()
        .find(|record| record.id == component)
        .map(|record| record.kind.clone())
        .ok_or_else(|| "no such component".to_owned())?;
    if let Some(schema) = registry.find(&kind)
        && !schema.removable
    {
        return Err(format!("{} cannot be removed", schema.label));
    }
    let dependents = component_dependents(&edit.entity, &kind, registry);
    if !dependents.is_empty() && !with_dependents {
        return Err(format!("{kind} is required by {}", dependents.join(", ")));
    }
    let mut doomed = vec![kind];
    let mut index = 0;
    while index < doomed.len() {
        for dependent in component_dependents(&edit.entity, &doomed[index], registry) {
            if !doomed.contains(&dependent) {
                doomed.push(dependent);
            }
        }
        index += 1;
    }
    edit.entity
        .components
        .retain(|record| !doomed.contains(&record.kind));
    edit.changed = doomed;
    Ok(edit)
}

/// Enables or disables one component as one undo entry.
pub fn set_component_enabled(document: &mut Document, target: &ComponentTarget, enabled: bool) {
    let Some(record) = document.content().find_entity(target.entity).cloned() else {
        return;
    };
    let mut after = record.clone();
    for part in &mut after.components {
        if part.id == target.component {
            part.enabled = enabled;
        }
    }
    if after == record {
        return;
    }
    document.apply(Command::set_entity(
        record,
        after,
        if enabled {
            "Enable Component"
        } else {
            "Disable Component"
        },
        DocumentChange::Structure,
    ));
}

/// Resets one component's values to its type defaults, keeping its identity and
/// enabled state.
pub fn reset_component(document: &mut Document, registry: &SchemaSet, target: &ComponentTarget) {
    let Some(record) = document.content().find_entity(target.entity).cloned() else {
        return;
    };
    let mut after = record.clone();
    for part in &mut after.components {
        if part.id != target.component {
            continue;
        }
        let Some(schema) = registry.find(&part.kind) else {
            return;
        };
        let mut fresh = make_component(schema);
        fresh.id = part.id;
        fresh.enabled = part.enabled;
        *part = fresh;
    }
    if after == record {
        return;
    }
    document.apply(Command::set_entity(
        record,
        after,
        "Reset Component",
        DocumentChange::Structure,
    ));
}

/// Moves one component within its entity's list by a number of positions;
/// negative moves earlier and the result is clamped to the list.
pub fn move_component(document: &mut Document, target: &ComponentTarget, delta: isize) {
    let Some(record) = document.content().find_entity(target.entity).cloned() else {
        return;
    };
    if delta == 0 {
        return;
    }
    let mut after = record.clone();
    let Some(from) = after
        .components
        .iter()
        .position(|component| component.id == target.component)
    else {
        return;
    };
    let last = after.components.len() as isize - 1;
    let to = (from as isize + delta).clamp(0, last) as usize;
    if from == to {
        return;
    }
    if to > from {
        after.components[from..=to].rotate_left(1);
    } else {
        after.components[to..=from].rotate_right(1);
    }
    document.apply(Command::set_entity(
        record,
        after,
        "Move Component",
        DocumentChange::Structure,
    ));
}

/// Overwrites one component's properties and enabled state with those of
/// another of the same type. Returns false when the entity is missing and an
/// error when the types differ.
pub fn paste_component_values(
    document: &mut Document,
    target: &ComponentTarget,
    source: &ComponentRecord,
) -> Result<bool, String> {
    let Some(record) = document.content().find_entity(target.entity).cloned() else {
        return Ok(false);
    };
    let mut after = record.clone();
    for part in &mut after.components {
        if part.id != target.component {
            continue;
        }
        if part.kind != source.kind {
            return Err(format!(
                "the clipboard holds a {}, not a {}",
                source.kind, part.kind
            ));
        }
        part.properties.clone_from(&source.properties);
        part.enabled = source.enabled;
    }
    if after == record {
        return Ok(true);
    }
    document.apply(Command::set_entity(
        record,
        after,
        "Paste Component Values",
        DocumentChange::Structure,
    ));
    Ok(true)
}
