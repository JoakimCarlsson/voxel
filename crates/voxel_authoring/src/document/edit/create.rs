//! Creating entities and placing assets in a document.

use std::path::Path;

use voxel_document::{
    AssetReference, EntityDocument, EntityRecord, Guid, PrefabInstanceRecord, SchemaSet,
};
use voxel_project::{AssetIndex, EntryKind, entry_kind_of};

use crate::document::command::Command;
use crate::document::components::{
    AUDIO_SOURCE, PARTICLE_EMITTER, VOXEL_MODEL, asset_value, is_ui_component, make_component,
    make_entity, set_property,
};
use crate::document::document::Document;
use crate::document::edit::component_edit::added_component;

/// One typed leaf of the Create menu, named and grouped by its component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateEntry {
    /// The category the entry is filed under.
    pub category: String,
    /// The label shown.
    pub label: String,
    /// The component type key the entry creates.
    pub component_type: String,
}

/// Parameters of an entity to create: parent, optional component type and
/// optional name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityRequest {
    /// The parent node; unknown parents fall back to the root.
    pub parent: Guid,
    /// The component type key to add, or empty for a bare entity.
    pub component_type: String,
    /// The entity name, or empty for the default.
    pub name: String,
}

/// Creates an entity with one component of a type whose single reference
/// property points at an asset; an unregistered type leaves the entity bare.
fn asset_entity(
    registry: &SchemaSet,
    name: String,
    type_key: &str,
    property: &str,
    asset: &AssetReference,
) -> EntityRecord {
    let mut entity = make_entity(name);
    let Some(schema) = registry.find(type_key) else {
        return entity;
    };
    let mut component = make_component(schema);
    set_property(&mut component, property, asset_value(asset));
    entity.components.push(component);
    entity
}

/// Creates an entity with a voxel model component referring to a model.
pub fn vox_entity(registry: &SchemaSet, name: String, model: &AssetReference) -> EntityRecord {
    asset_entity(registry, name, VOXEL_MODEL, "asset", model)
}

/// Creates an entity with an audio source component referring to a resource.
fn audio_entity(registry: &SchemaSet, name: String, resource: &AssetReference) -> EntityRecord {
    asset_entity(registry, name, AUDIO_SOURCE, "resource", resource)
}

/// Creates an entity with a particle emitter component referring to an effect.
fn particles_entity(registry: &SchemaSet, name: String, effect: &AssetReference) -> EntityRecord {
    asset_entity(registry, name, PARTICLE_EMITTER, "effect", effect)
}

/// Creates an instance of a prefab with a new identity.
pub fn prefab_instance(name: String, prefab: &AssetReference) -> PrefabInstanceRecord {
    PrefabInstanceRecord {
        id: Guid::generate(),
        name,
        prefab: prefab.clone(),
        ..PrefabInstanceRecord::default()
    }
}

/// Lists one Create menu entry for every registered component type.
pub fn create_entries(registry: &SchemaSet) -> Vec<CreateEntry> {
    registry
        .types
        .iter()
        .map(|schema| CreateEntry {
            category: schema.category.clone(),
            label: schema.label.clone(),
            component_type: schema.key.clone(),
        })
        .collect()
}

/// Finds the nearest node at or above the selection that carries an interface
/// component; unset when there is none.
pub fn interface_parent(document: &EntityDocument, registry: &SchemaSet, selected: Guid) -> Guid {
    let mut node = selected;
    while node.valid() {
        if let Some(record) = document.find_entity(node)
            && record
                .components
                .iter()
                .any(|component| is_ui_component(registry, &component.kind))
        {
            return node;
        }
        node = document.node_parent(node);
    }
    Guid::NONE
}

/// Chooses the parent for a new entity: the nearest interface ancestor for
/// interface types, otherwise the selection when `as_child` is set or the root.
pub fn creation_parent(
    document: &EntityDocument,
    registry: &SchemaSet,
    selected: Guid,
    component_type: &str,
    as_child: bool,
) -> Guid {
    if is_ui_component(registry, component_type) {
        return interface_parent(document, registry, selected);
    }
    if as_child { selected } else { Guid::NONE }
}

/// Creates an entity with an optional component as one undo entry and selects
/// it; returns the new node.
pub fn create_entity(
    document: &mut Document,
    registry: &SchemaSet,
    request: &EntityRequest,
) -> Result<Guid, String> {
    let mut next = document.state().clone();
    let parent = if next.content.has_node(request.parent) {
        request.parent
    } else {
        Guid::NONE
    };
    let schema = if request.component_type.is_empty() {
        None
    } else {
        Some(
            registry
                .find(&request.component_type)
                .ok_or_else(|| format!("no component type named {}", request.component_type))?,
        )
    };
    let wanted = schema.map_or_else(|| "Entity".to_owned(), |schema| schema.label.clone());
    let name = if request.name.is_empty() {
        &wanted
    } else {
        &request.name
    };
    let mut entity = make_entity(next.content.unique_node_name(name));
    entity.parent = parent;
    entity.order = next.content.next_sibling_order(parent);
    if let Some(schema) = schema {
        entity = added_component(&entity, schema, registry)?.entity;
    }
    let added = entity.id;
    next.content.entities.push(entity);
    document.apply(Command::replace_state(
        next,
        format!("Create {wanted}"),
        added,
    ));
    document.selection_mut().set(added);
    Ok(added)
}

/// Whether an asset of the kind can be placed in a document.
fn is_placeable_entry(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Vox
            | EntryKind::Prefab
            | EntryKind::Ui
            | EntryKind::Audio
            | EntryKind::AudioResource
            | EntryKind::Particles
    )
}

/// Places an asset from the project in the document as one undo entry and
/// selects it: a prefab or interface becomes an instance, other assets become
/// an entity. The asset identity comes from the asset index.
pub fn instantiate_asset(
    document: &mut Document,
    registry: &SchemaSet,
    assets: &AssetIndex,
    relative: &str,
    parent: Guid,
) -> Result<Guid, String> {
    let kind = entry_kind_of(Path::new(relative));
    if !is_placeable_entry(kind) {
        return Err(format!("{relative} cannot be placed in a document"));
    }
    let reference = AssetReference {
        asset: assets.id_for(relative),
        last_known_path: relative.to_owned(),
    };
    if !reference.asset.valid() {
        return Err(format!("No .meta sidecar for {relative}"));
    }
    let mut next = document.state().clone();
    let parent = if next.content.has_node(parent) {
        parent
    } else {
        Guid::NONE
    };
    let name = Path::new(relative)
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let unique = next.content.unique_node_name(&name);
    let added;
    if kind == EntryKind::Prefab || kind == EntryKind::Ui {
        let mut instance = prefab_instance(unique, &reference);
        instance.parent = parent;
        instance.order = next.content.next_sibling_order(parent);
        added = instance.id;
        next.content.instances.push(instance);
    } else {
        let mut created = match kind {
            EntryKind::Audio | EntryKind::AudioResource => {
                audio_entity(registry, unique, &reference)
            }
            EntryKind::Particles => particles_entity(registry, unique, &reference),
            _ => vox_entity(registry, unique, &reference),
        };
        created.parent = parent;
        created.order = next.content.next_sibling_order(parent);
        added = created.id;
        next.content.entities.push(created);
    }
    document.apply(Command::replace_state(next, "Add Asset", added));
    document.selection_mut().set(added);
    Ok(added)
}
