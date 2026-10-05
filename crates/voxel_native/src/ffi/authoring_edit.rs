//! The editing rules of the authoring call: components, prefab overrides,
//! nodes, transforms and creation, over the open documents of
//! [`authoring`](super::authoring).
//!
//! Operations that only compute from their request take the data they need and
//! answer with data; those that edit a document run on the document the call
//! names, as one undo entry each.

use voxel_authoring::document::{
    ComponentEdit, EntityRequest, added_component, clear_instance_override,
    clear_instance_overrides, commit_node_transform, create_empty_parent, create_entity,
    create_entries, creation_parent, extracted_prefab, insert_nodes, instantiate_asset,
    interface_parent, merge_overrides, move_component, move_nodes, orphaned_overrides,
    paste_component_values, prefab_instance, preview_node_transform, remove_nodes,
    removed_component, rename_node, reset_component, set_component_enabled, set_instance_override,
    set_nodes_active, unpack_instance, vox_entity,
};
use voxel_project::AssetIndex;

use super::authoring::{
    get_asset_reference, get_component_record, get_entity_record, get_guids, get_instance_record,
    get_registry, get_target, list_of, lock_synced, put_entity_record, put_guids,
    put_instance_record, with_edit,
};
use super::document_layout::{get_document, get_value, put_document, put_value};
use super::wire::{Reader, Writer};

/// Adds a component and its prerequisites to a copy of an entity.
const OP_COMPONENT_ADDED: u32 = 50;
/// Removes a component from a copy of an entity.
const OP_COMPONENT_REMOVED: u32 = 51;
/// Enables or disables a component.
const OP_SET_COMPONENT_ENABLED: u32 = 52;
/// Resets a component to its defaults.
const OP_RESET_COMPONENT: u32 = 53;
/// Moves a component within its entity.
const OP_MOVE_COMPONENT: u32 = 54;
/// Pastes component values.
const OP_PASTE_COMPONENT_VALUES: u32 = 55;
/// Finds the overrides that no longer match their prefab.
const OP_ORPHANED_OVERRIDES: u32 = 56;
/// Sets one property override.
const OP_SET_INSTANCE_OVERRIDE: u32 = 57;
/// Removes one property override.
const OP_CLEAR_INSTANCE_OVERRIDE: u32 = 58;
/// Removes every override of an instance.
const OP_CLEAR_INSTANCE_OVERRIDES: u32 = 59;
/// Bakes an instance's overrides into its prefab content.
const OP_MERGE_OVERRIDES: u32 = 60;
/// Replaces an instance with copies of its content.
const OP_UNPACK_INSTANCE: u32 = 61;
/// Copies nodes into a prefab asset.
const OP_EXTRACTED_PREFAB: u32 = 62;
/// Shows a transform without an undo entry.
const OP_PREVIEW_NODE_TRANSFORM: u32 = 63;
/// Records a finished transform edit.
const OP_COMMIT_NODE_TRANSFORM: u32 = 64;
/// Creates an entity with a voxel model.
const OP_VOX_ENTITY: u32 = 65;
/// Creates an instance of a prefab.
const OP_PREFAB_INSTANCE: u32 = 66;
/// Lists the Create menu entries.
const OP_CREATE_ENTRIES: u32 = 67;
/// Finds the nearest interface ancestor.
const OP_INTERFACE_PARENT: u32 = 68;
/// Chooses the parent of a new entity.
const OP_CREATION_PARENT: u32 = 69;
/// Creates an entity.
const OP_CREATE_ENTITY: u32 = 70;
/// Renames a node.
const OP_RENAME_NODE: u32 = 71;
/// Removes nodes.
const OP_REMOVE_NODES: u32 = 72;
/// Groups nodes under a new entity.
const OP_CREATE_EMPTY_PARENT: u32 = 73;
/// Reparents and reorders nodes.
const OP_MOVE_NODES: u32 = 74;
/// Sets the active flag of nodes.
const OP_SET_NODES_ACTIVE: u32 = 75;
/// Copies nodes under a parent.
const OP_INSERT_NODES: u32 = 76;
/// Places an asset in the document.
const OP_INSTANTIATE_ASSET: u32 = 77;

/// Appends the outcome of a fallible operation: whether it succeeded, then the
/// value or the failure text.
fn put_outcome<T>(
    out: &mut Writer,
    outcome: Result<T, String>,
    put_value: impl FnOnce(&mut Writer, T) -> Result<(), String>,
) -> Result<(), String> {
    match outcome {
        Ok(value) => {
            out.bool(true);
            put_value(out, value)
        }
        Err(error) => {
            out.bool(false);
            out.str(&error)
        }
    }
}

/// Appends the edited entity and the changed component types of a component
/// edit.
fn put_component_edit(out: &mut Writer, edit: &ComponentEdit) -> Result<(), String> {
    put_entity_record(out, &edit.entity)?;
    out.len(edit.changed.len())?;
    for changed in &edit.changed {
        out.str(changed)?;
    }
    Ok(())
}

/// Runs the operations on components.
fn dispatch_components(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    match op {
        OP_COMPONENT_ADDED => {
            let entity = get_entity_record(input)?;
            let key = input.str()?;
            let registry = get_registry(input)?;
            let edit = registry
                .find(&key)
                .ok_or_else(|| format!("no component type named {key}"))
                .and_then(|schema| added_component(&entity, schema, &registry));
            put_outcome(out, edit, |out, edit| put_component_edit(out, &edit))?;
        }
        OP_COMPONENT_REMOVED => {
            let entity = get_entity_record(input)?;
            let component = input.guid()?;
            let registry = get_registry(input)?;
            let with_dependents = input.bool()?;
            let edit = removed_component(&entity, component, &registry, with_dependents);
            put_outcome(out, edit, |out, edit| put_component_edit(out, &edit))?;
        }
        OP_SET_COMPONENT_ENABLED => {
            let target = get_target(input)?;
            let enabled = input.bool()?;
            with_edit(list, subject, |document| {
                set_component_enabled(document, &target, enabled);
                Ok(())
            })?;
        }
        OP_RESET_COMPONENT => {
            let target = get_target(input)?;
            let registry = get_registry(input)?;
            with_edit(list, subject, |document| {
                reset_component(document, &registry, &target);
                Ok(())
            })?;
        }
        OP_MOVE_COMPONENT => {
            let target = get_target(input)?;
            let delta = isize::try_from(input.i64()?).unwrap_or(0);
            with_edit(list, subject, |document| {
                move_component(document, &target, delta);
                Ok(())
            })?;
        }
        OP_PASTE_COMPONENT_VALUES => {
            let target = get_target(input)?;
            let source = get_component_record(input)?;
            let outcome = with_edit(list, subject, |document| {
                Ok(paste_component_values(document, &target, &source))
            })?;
            match outcome {
                Ok(done) => {
                    out.bool(done);
                    out.str("")?;
                }
                Err(error) => {
                    out.bool(false);
                    out.str(&error)?;
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on prefab instances.
fn dispatch_overrides(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    match op {
        OP_ORPHANED_OVERRIDES => {
            let instance = get_instance_record(input)?;
            let source = get_document(input)?;
            let registry = get_registry(input)?;
            let found = orphaned_overrides(&instance, &source, &registry);
            out.len(found.len())?;
            for diagnostic in &found {
                out.guid(diagnostic.value.entity);
                out.guid(diagnostic.value.component);
                out.str(&diagnostic.value.property)?;
                put_value(out, &diagnostic.value.value)?;
                out.str(&diagnostic.message)?;
            }
        }
        OP_SET_INSTANCE_OVERRIDE => {
            let node = input.guid()?;
            let target = get_target(input)?;
            let property = input.str()?;
            let value = get_value(input)?;
            with_edit(list, subject, |document| {
                set_instance_override(document, node, &target, &property, &value);
                Ok(())
            })?;
        }
        OP_CLEAR_INSTANCE_OVERRIDE => {
            let node = input.guid()?;
            let target = get_target(input)?;
            let property = input.str()?;
            with_edit(list, subject, |document| {
                clear_instance_override(document, node, &target, &property);
                Ok(())
            })?;
        }
        OP_CLEAR_INSTANCE_OVERRIDES => {
            let node = input.guid()?;
            with_edit(list, subject, |document| {
                clear_instance_overrides(document, node);
                Ok(())
            })?;
        }
        OP_MERGE_OVERRIDES => {
            let instance = get_instance_record(input)?;
            let mut source = get_document(input)?;
            out.bool(merge_overrides(&instance, &mut source));
            put_document(out, &source)?;
        }
        OP_UNPACK_INSTANCE => {
            let node = input.guid()?;
            let source = get_document(input)?;
            let outcome = with_edit(list, subject, |document| {
                Ok(unpack_instance(document, node, &source))
            })?;
            put_outcome(out, outcome, |out, added| put_guids(out, &added))?;
        }
        OP_EXTRACTED_PREFAB => {
            let content = get_document(input)?;
            let nodes = get_guids(input)?;
            put_outcome(out, extracted_prefab(&content, &nodes), |out, asset| {
                put_document(out, &asset.content)
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on nodes and creation.
fn dispatch_nodes(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    match op {
        OP_PREVIEW_NODE_TRANSFORM => {
            let node = input.guid()?;
            let transform = input.transform()?;
            let target = list_of(list)?;
            let mut open = lock_synced(&target);
            preview_node_transform(open.edit(subject)?, node, &transform);
            out.u64(open.revision_of(subject)?);
        }
        OP_COMMIT_NODE_TRANSFORM => {
            let node = input.guid()?;
            let before = input.transform()?;
            let after = input.transform()?;
            let name = input.str()?;
            with_edit(list, subject, |document| {
                commit_node_transform(document, node, &before, &after, &name);
                Ok(())
            })?;
        }
        OP_RENAME_NODE => {
            let node = input.guid()?;
            let wanted = input.str()?;
            with_edit(list, subject, |document| {
                rename_node(document, node, &wanted);
                Ok(())
            })?;
        }
        OP_REMOVE_NODES => {
            let nodes = get_guids(input)?;
            let name = input.str()?;
            with_edit(list, subject, |document| {
                remove_nodes(document, &nodes, &name);
                Ok(())
            })?;
        }
        OP_CREATE_EMPTY_PARENT => {
            let nodes = get_guids(input)?;
            out.guid(with_edit(list, subject, |document| {
                Ok(create_empty_parent(document, &nodes))
            })?);
        }
        OP_MOVE_NODES => {
            let nodes = get_guids(input)?;
            let parent = input.guid()?;
            let index = usize::try_from(input.u64()?).unwrap_or(usize::MAX);
            with_edit(list, subject, |document| {
                move_nodes(document, &nodes, parent, index);
                Ok(())
            })?;
        }
        OP_SET_NODES_ACTIVE => {
            let nodes = get_guids(input)?;
            let active = input.bool()?;
            with_edit(list, subject, |document| {
                set_nodes_active(document, &nodes, active);
                Ok(())
            })?;
        }
        OP_INSERT_NODES => {
            let source = get_document(input)?;
            let parent = input.guid()?;
            let name = input.str()?;
            let added = with_edit(list, subject, |document| {
                Ok(insert_nodes(document, &source, parent, &name))
            })?;
            put_guids(out, &added)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations that create entities and place assets.
fn dispatch_creation(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    match op {
        OP_VOX_ENTITY => {
            let registry = get_registry(input)?;
            let name = input.str()?;
            let model = get_asset_reference(input)?;
            put_entity_record(out, &vox_entity(&registry, name, &model))?;
        }
        OP_PREFAB_INSTANCE => {
            let name = input.str()?;
            let prefab = get_asset_reference(input)?;
            put_instance_record(out, &prefab_instance(name, &prefab))?;
        }
        OP_CREATE_ENTRIES => {
            let registry = get_registry(input)?;
            let entries = create_entries(&registry);
            out.len(entries.len())?;
            for entry in &entries {
                out.str(&entry.category)?;
                out.str(&entry.label)?;
                out.str(&entry.component_type)?;
            }
        }
        OP_INTERFACE_PARENT => {
            let content = get_document(input)?;
            let registry = get_registry(input)?;
            let selected = input.guid()?;
            out.guid(interface_parent(&content, &registry, selected));
        }
        OP_CREATION_PARENT => {
            let content = get_document(input)?;
            let registry = get_registry(input)?;
            let selected = input.guid()?;
            let component_type = input.str()?;
            let as_child = input.bool()?;
            out.guid(creation_parent(
                &content,
                &registry,
                selected,
                &component_type,
                as_child,
            ));
        }
        OP_CREATE_ENTITY => {
            let registry = get_registry(input)?;
            let request = EntityRequest {
                parent: input.guid()?,
                component_type: input.str()?,
                name: input.str()?,
            };
            let outcome = with_edit(list, subject, |document| {
                Ok(create_entity(document, &registry, &request))
            })?;
            put_outcome(out, outcome, |out, added| {
                out.guid(added);
                Ok(())
            })?;
        }
        OP_INSTANTIATE_ASSET => {
            let registry = get_registry(input)?;
            let relative = input.str()?;
            let id = input.guid()?;
            let parent = input.guid()?;
            let mut assets = AssetIndex::new();
            assets.add(id, relative.clone());
            let outcome = with_edit(list, subject, |document| {
                Ok(instantiate_asset(
                    document, &registry, &assets, &relative, parent,
                ))
            })?;
            put_outcome(out, outcome, |out, added| {
                out.guid(added);
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the editing operations.
pub(super) fn dispatch(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_COMPONENT_ADDED..=OP_INSTANTIATE_ASSET).contains(&op) {
        return Ok(false);
    }
    Ok(dispatch_components(op, list, subject, input, out)?
        || dispatch_overrides(op, list, subject, input, out)?
        || dispatch_nodes(op, list, subject, input, out)?
        || dispatch_creation(op, list, subject, input, out)?)
}
