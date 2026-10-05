//! The document operations that need the whole document: inserting a fragment
//! under fresh identifiers and resolving a prefab instance's overrides.

use std::collections::HashMap;

use crate::guid::Guid;
use crate::property::{PropertyType, PropertyValue};
use crate::records::{EntityDocument, EntityRecord, PrefabInstanceRecord, PropertyOverride};

/// Deepest parent chain any walk follows.
pub const MAX_DEPTH: i32 = 4096;

/// Maps each original identifier to its freshly generated replacement.
type GuidMap = HashMap<Guid, Guid>;

/// Rewrites entity and component references in a value, and in the elements of
/// an array, through an identifier mapping; unmapped identifiers stay.
fn remap_value(value: &mut PropertyValue, mapping: &GuidMap) {
    if value.kind == PropertyType::Array {
        for item in &mut value.items {
            remap_value(item, mapping);
        }
        return;
    }
    if value.kind != PropertyType::EntityRef && value.kind != PropertyType::ComponentRef {
        return;
    }
    for instance in &mut value.entity.instances {
        *instance = mapped(mapping, *instance);
    }
    value.entity.entity = mapped(mapping, value.entity.entity);
    if value.kind == PropertyType::ComponentRef {
        value.component = mapped(mapping, value.component);
    }
}

/// Generates a new identifier for every entity, component and prefab instance
/// of a document, keeping the entries already in the mapping.
fn collect_ids(document: &EntityDocument, mapping: &mut GuidMap) {
    for entity in &document.entities {
        mapping.entry(entity.id).or_insert_with(Guid::generate);
        for component in &entity.components {
            mapping.entry(component.id).or_insert_with(Guid::generate);
        }
    }
    for instance in &document.instances {
        mapping.entry(instance.id).or_insert_with(Guid::generate);
    }
}

/// The replacement of an identifier, or the identifier itself when unmapped.
fn mapped(mapping: &GuidMap, id: Guid) -> Guid {
    mapping.get(&id).copied().unwrap_or(id)
}

impl EntityDocument {
    /// The entity with an identity.
    pub fn find_entity(&self, id: Guid) -> Option<&EntityRecord> {
        self.entities.iter().find(|entity| entity.id == id)
    }

    /// The prefab instance with an identity.
    pub fn find_instance(&self, id: Guid) -> Option<&PrefabInstanceRecord> {
        self.instances.iter().find(|instance| instance.id == id)
    }

    /// Whether a node with the identity exists.
    pub fn has_node(&self, id: Guid) -> bool {
        self.find_entity(id).is_some() || self.find_instance(id).is_some()
    }

    /// The parent of a node; unset when absent or a root.
    pub fn node_parent(&self, id: Guid) -> Guid {
        if let Some(entity) = self.find_entity(id) {
            return entity.parent;
        }
        self.find_instance(id)
            .map_or(Guid::NONE, |instance| instance.parent)
    }

    /// The number of ancestors of a node.
    pub fn node_depth(&self, node: Guid) -> i32 {
        let mut depth = 0;
        let mut current = self.node_parent(node);
        while current.valid() && depth < MAX_DEPTH {
            depth += 1;
            current = self.node_parent(current);
        }
        depth
    }

    /// The order a new last child of a parent takes.
    pub fn next_sibling_order(&self, parent: Guid) -> i32 {
        let entities = self
            .entities
            .iter()
            .filter(|entity| entity.parent == parent)
            .map(|entity| entity.order);
        let instances = self
            .instances
            .iter()
            .filter(|instance| instance.parent == parent)
            .map(|instance| instance.order);
        entities.chain(instances).fold(0_i32, |next, order| {
            if order >= next {
                order.saturating_add(1)
            } else {
                next
            }
        })
    }

    /// A name no node of the document uses, built from the wanted one.
    pub fn unique_node_name(&self, wanted: &str) -> String {
        let taken = |name: &str| {
            self.entities.iter().any(|record| record.name == name)
                || self.instances.iter().any(|record| record.name == name)
        };
        let base = if wanted.is_empty() { "Entity" } else { wanted };
        if !taken(base) {
            return base.to_owned();
        }
        (2..10_000)
            .map(|suffix| format!("{base} {suffix}"))
            .find(|candidate| !taken(candidate))
            .unwrap_or_else(|| base.to_owned())
    }

    /// Copies a fragment into the document under a parent with fresh
    /// identifiers, remapping references inside it; returns the new roots.
    pub fn insert_fragment(&mut self, source: &Self, parent: Guid) -> Vec<Guid> {
        let mut mapping = GuidMap::new();
        collect_ids(source, &mut mapping);
        let mut roots = Vec::new();
        let mut order = self.next_sibling_order(parent);

        for entity in &source.entities {
            let mut copy = entity.clone();
            copy.id = mapped(&mapping, entity.id);
            copy.parent = if entity.parent.valid() {
                mapped(&mapping, entity.parent)
            } else {
                parent
            };
            if !entity.parent.valid() {
                copy.name = self.unique_node_name(&copy.name);
                copy.order = order;
                order += 1;
                roots.push(copy.id);
            }
            for component in &mut copy.components {
                component.id = mapped(&mapping, component.id);
                for property in &mut component.properties {
                    remap_value(&mut property.value, &mapping);
                }
            }
            self.entities.push(copy);
        }
        for instance in &source.instances {
            let mut copy = instance.clone();
            copy.id = mapped(&mapping, instance.id);
            copy.parent = if instance.parent.valid() {
                mapped(&mapping, instance.parent)
            } else {
                parent
            };
            if !instance.parent.valid() {
                copy.name = self.unique_node_name(&copy.name);
                copy.order = order;
                order += 1;
                roots.push(copy.id);
            }
            self.instances.push(copy);
        }
        roots
    }

    /// The document with an instance's overrides applied to every prefab entity.
    pub fn effective_document(&self, instance: &PrefabInstanceRecord) -> Self {
        Self {
            entities: self
                .entities
                .iter()
                .map(|entity| effective_entity(entity, Some(instance)))
                .collect(),
            instances: self.instances.clone(),
        }
    }
}

/// The override an instance holds for one property.
pub fn find_override<'a>(
    instance: &'a PrefabInstanceRecord,
    entity: Guid,
    component: Guid,
    property: &str,
) -> Option<&'a PropertyOverride> {
    instance.overrides.iter().find(|candidate| {
        candidate.entity == entity
            && candidate.component == component
            && candidate.property == property
    })
}

/// A prefab entity with an instance's overrides applied; a copy when there is none.
pub fn effective_entity(
    source: &EntityRecord,
    instance: Option<&PrefabInstanceRecord>,
) -> EntityRecord {
    let mut result = source.clone();
    let Some(instance) = instance else {
        return result;
    };
    if let Some(value) = find_override(instance, source.id, Guid::NONE, "name") {
        result.name.clone_from(&value.value.text);
    }
    if let Some(value) = find_override(instance, source.id, Guid::NONE, "transform") {
        result.transform = value.value.transform;
    }
    if let Some(value) = find_override(instance, source.id, Guid::NONE, "active") {
        result.active = value.value.boolean;
    }
    for component in &mut result.components {
        for entry in &mut component.properties {
            if let Some(value) = find_override(instance, source.id, component.id, &entry.key)
                && value.value.kind == entry.value.kind
            {
                entry.value = value.value.clone();
            }
        }
    }
    result
}
