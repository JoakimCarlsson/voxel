//! Prefab instance overrides: setting, clearing, checking, baking, unpacking
//! and extracting a prefab from nodes.

use voxel_document::{
    EntityAsset, EntityDocument, Guid, PrefabInstanceRecord, PropertyOverride, PropertyType,
    PropertyValue, SchemaSet,
};

use crate::document::command::Command;
use crate::document::document::Document;
use crate::document::kind::{ComponentTarget, DocumentChange};
use crate::document::nodes::{
    extracted_nodes, find_entity_mut, inserted_document, removed_nodes, selection_roots,
    set_node_name,
};

/// A prefab instance override that no longer matches its source, with the
/// reason.
#[derive(Clone, Debug, PartialEq)]
pub struct OverrideDiagnostic {
    /// The override.
    pub value: PropertyOverride,
    /// Why it no longer matches.
    pub message: String,
}

/// Finds overrides whose entity, component or property is gone from the source
/// prefab or changed type.
pub fn orphaned_overrides(
    instance: &PrefabInstanceRecord,
    source: &EntityDocument,
    registry: &SchemaSet,
) -> Vec<OverrideDiagnostic> {
    let mut found = Vec::new();
    let mut report = |value: &PropertyOverride, message: &str| {
        found.push(OverrideDiagnostic {
            value: value.clone(),
            message: message.to_owned(),
        });
    };
    for value in &instance.overrides {
        let Some(entity) = source.find_entity(value.entity) else {
            report(value, "the prefab no longer has that entity");
            continue;
        };
        let Some(component) = entity
            .components
            .iter()
            .find(|candidate| candidate.id == value.component)
        else {
            report(value, "the prefab no longer has that component");
            continue;
        };
        let property = registry
            .find(&component.kind)
            .and_then(|schema| schema.find_property(&value.property));
        let Some(property) = property else {
            report(value, "the component no longer has that property");
            continue;
        };
        if property.kind != value.value.kind {
            report(value, "the property changed type");
        }
    }
    found
}

/// Sets or replaces one property override on a prefab instance as one undo
/// entry; unknown instances are ignored.
pub fn set_instance_override(
    document: &mut Document,
    node: Guid,
    target: &ComponentTarget,
    property: &str,
    value: &PropertyValue,
) {
    let Some(record) = document.content().find_instance(node).cloned() else {
        return;
    };
    let mut after = record.clone();
    let existing = after.overrides.iter_mut().find(|existing| {
        existing.entity == target.entity
            && existing.component == target.component
            && existing.property == property
    });
    match existing {
        Some(existing) => existing.value = value.clone(),
        None => after.overrides.push(PropertyOverride {
            entity: target.entity,
            component: target.component,
            property: property.to_owned(),
            value: value.clone(),
        }),
    }
    document.apply(Command::set_instance(
        record,
        after,
        "Override",
        DocumentChange::Structure,
    ));
}

/// Removes one property override from a prefab instance as one undo entry, when
/// it exists.
pub fn clear_instance_override(
    document: &mut Document,
    node: Guid,
    target: &ComponentTarget,
    property: &str,
) {
    let Some(record) = document.content().find_instance(node).cloned() else {
        return;
    };
    let mut after = record.clone();
    after.overrides.retain(|existing| {
        !(existing.entity == target.entity
            && existing.component == target.component
            && existing.property == property)
    });
    if after.overrides.len() == record.overrides.len() {
        return;
    }
    document.apply(Command::set_instance(
        record,
        after,
        "Revert Override",
        DocumentChange::Structure,
    ));
}

/// Removes every override from a prefab instance as one undo entry, when it has
/// any.
pub fn clear_instance_overrides(document: &mut Document, node: Guid) {
    let Some(record) = document.content().find_instance(node).cloned() else {
        return;
    };
    if record.overrides.is_empty() {
        return;
    }
    let mut after = record.clone();
    after.overrides.clear();
    document.apply(Command::set_instance(
        record,
        after,
        "Apply Prefab",
        DocumentChange::Structure,
    ));
}

/// Bakes an instance's overrides into the prefab content; returns whether the
/// content changed.
pub fn merge_overrides(instance: &PrefabInstanceRecord, source: &mut EntityDocument) -> bool {
    let updated = source.effective_document(instance);
    if updated == *source {
        return false;
    }
    *source = updated;
    true
}

/// Replaces a prefab instance with copies of its effective content as one undo
/// entry and clears the selection; returns the new root nodes.
pub fn unpack_instance(
    document: &mut Document,
    node: Guid,
    source: &EntityDocument,
) -> Result<Vec<Guid>, String> {
    let Some(record) = document.content().find_instance(node).cloned() else {
        return Err("that node is not a prefab instance".to_owned());
    };
    let mut next = document.state().clone();
    let content = source.effective_document(&record);
    let added = inserted_document(&mut next.content, &content, record.parent);
    for root in &added {
        let Some(entity) = find_entity_mut(&mut next.content, *root) else {
            continue;
        };
        entity.transform = record.transform * entity.transform;
        entity.order = record.order;
        entity.active = entity.active && record.active;
    }
    if added.len() == 1 {
        set_node_name(&mut next.content, added[0], record.name.clone());
    }
    next.content = removed_nodes(&next.content, &[node]);
    document.apply(Command::replace_state(next, "Unpack Prefab", Guid::NONE));
    document.selection_mut().clear();
    Ok(added)
}

/// Copies the selected subtrees into a new prefab asset, refusing when a
/// reference points outside them.
pub fn extracted_prefab(document: &EntityDocument, nodes: &[Guid]) -> Result<EntityAsset, String> {
    let roots = selection_roots(document, nodes);
    if roots.is_empty() {
        return Err("Name the nodes to extract".to_owned());
    }
    let asset = EntityAsset {
        id: Guid::NONE,
        content: extracted_nodes(document, &roots),
    };
    for entity in &asset.content.entities {
        for component in &entity.components {
            for entry in &component.properties {
                if entry.value.kind != PropertyType::EntityRef
                    && entry.value.kind != PropertyType::ComponentRef
                {
                    continue;
                }
                if entry.value.entity.entity.valid()
                    && !asset.content.has_node(entry.value.entity.entity)
                {
                    return Err(format!(
                        "Clear the reference {} on {} before extracting a prefab: it leaves the selection",
                        entry.key, entity.name
                    ));
                }
            }
        }
    }
    Ok(asset)
}
