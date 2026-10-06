//! The `entity` commands: creating, deleting, renaming, moving and showing
//! nodes, and writing their local transform.

use voxel_authoring::document::nodes::{child_nodes, is_ancestor, node_name, node_transform};
use voxel_authoring::document::{
    EntityRequest, commit_node_transform, create_entity, instantiate_asset, move_nodes,
    remove_nodes, rename_node,
};
use voxel_document::Guid;

use super::describe::{
    basis_from_euler_degrees, euler_degrees_from_basis, from_transform, read_vector,
};
use super::numbers::stoull;
use super::targets::{
    finish, locate_node, node_address, read_address, read_optional_address, relative_path,
    show_address,
};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, dry_run, format_address, optional_argument,
    required, resolve_node, saved, value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, fields};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "entity",
            "create",
            "Create an entity, optionally with one component",
            entity_create,
        )
        .mutating()
        .with_arguments(vec![optional_argument(
            "document",
            ArgumentType::Address,
            "The document to create it in",
        )])
        .with_options(vec![
            value_option("parent", ArgumentType::Address, "The parent node"),
            value_option("type", ArgumentType::String, "A component type to add"),
            value_option(
                "asset",
                ArgumentType::Path,
                "A model or prefab to place instead",
            ),
            value_option("name", ArgumentType::String, "The entity's name"),
        ]),
        CommandSpec::new(
            "entity",
            "delete",
            "Delete a node and its subtree",
            entity_delete,
        )
        .mutating()
        .with_arguments(vec![required("address", ArgumentType::Address, "A node")]),
        CommandSpec::new("entity", "rename", "Rename a node", entity_rename)
            .mutating()
            .with_arguments(vec![
                required("address", ArgumentType::Address, "A node"),
                required("name", ArgumentType::String, "The new name"),
            ]),
        CommandSpec::new(
            "entity",
            "reparent",
            "Move a node under another parent, keeping its place in the world",
            entity_reparent,
        )
        .mutating()
        .with_arguments(vec![required("address", ArgumentType::Address, "A node")])
        .with_options(vec![
            value_option(
                "parent",
                ArgumentType::Address,
                "The new parent, empty for the root",
            ),
            value_option("index", ArgumentType::Integer, "Where among its siblings"),
        ]),
        CommandSpec::new(
            "entity",
            "reorder",
            "Move a node among its siblings",
            entity_reorder,
        )
        .mutating()
        .with_arguments(vec![
            required("address", ArgumentType::Address, "A node"),
            required("index", ArgumentType::Integer, "The sibling index"),
        ]),
        CommandSpec::new("entity", "show", "Print one node", entity_show)
            .with_arguments(vec![required("address", ArgumentType::Address, "A node")]),
        CommandSpec::new(
            "entity",
            "transform",
            "Read and write a node's local transform",
            entity_transform,
        )
        .mutating()
        .with_arguments(vec![required("address", ArgumentType::Address, "A node")])
        .with_options(vec![
            value_option("position", ArgumentType::String, "x,y,z"),
            value_option(
                "rotation",
                ArgumentType::String,
                "pitch,yaw,roll in degrees",
            ),
            value_option("scale", ArgumentType::String, "x,y,z"),
        ]),
    ]
}

/// The failure for a parent that is not a node of the document.
fn unknown_node(relative: &str, node: Guid) -> Failure {
    Failure::at(
        ExitCode::Usage,
        "unknown_entity",
        format!("{relative} has no node {}", node.to_text()),
        format_address(relative, node, Guid::NONE),
    )
}

/// The address of a parent, empty for the root.
fn parent_address(relative: &str, parent: Guid) -> String {
    if parent.valid() {
        format_address(relative, parent, Guid::NONE)
    } else {
        String::new()
    }
}

/// Creates an entity, or places an asset, in a document.
fn create(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let primary = read_optional_address(call.argument(0))?;
    let parent = read_optional_address(&call.option_or("parent", ""))?;
    let spec = if primary.has_document() {
        primary.document.clone()
    } else {
        parent.document.clone()
    };
    if spec.is_empty() {
        return Err(Failure::new(
            ExitCode::Usage,
            "no_document",
            "Name the document to create the entity in",
        ));
    }
    let handle = context.document(&spec)?;
    let relative = relative_path(context, handle);
    let request = EntityRequest {
        parent: if parent.entity.valid() {
            parent.entity
        } else {
            primary.entity
        },
        component_type: call.option_or("type", ""),
        name: call.option_or("name", ""),
    };
    if request.parent.valid()
        && !context
            .open_document(handle)
            .document
            .content()
            .has_node(request.parent)
    {
        return Err(unknown_node(&relative, request.parent));
    }
    if !request.component_type.is_empty()
        && context.registry().find(&request.component_type).is_none()
    {
        return Err(Failure::about(
            ExitCode::Validation,
            "unknown_component_type",
            format!("No component type is named {}", request.component_type),
            format_address(&relative, request.parent, Guid::NONE),
            request.component_type.as_str(),
        ));
    }
    let asset = call.option_or("asset", "");
    let mut out = Value::object();
    out.set("document", relative.as_str());
    out.set("parent", parent_address(&relative, request.parent));
    if !asset.is_empty() && !context.assets().id_for(&asset).valid() {
        return Err(Failure::about(
            ExitCode::Validation,
            "unknown_asset",
            format!("No asset in this project is {asset}"),
            relative.as_str(),
            asset.as_str(),
        ));
    }
    if context.options().dry_run {
        out.set("type", request.component_type.as_str());
        out.set("asset", asset.as_str());
        return Ok(dry_run(out, "Create Entity"));
    }
    let created = {
        let bench = context.workbench(handle);
        if asset.is_empty() {
            create_entity(
                &mut bench.open.document,
                bench.registry.schema_set(),
                &request,
            )
        } else {
            instantiate_asset(
                &mut bench.open.document,
                bench.registry.schema_set(),
                bench.assets,
                &asset,
                request.parent,
            )
        }
    };
    let added = match created {
        Ok(added) if added.valid() => added,
        Ok(_) => {
            return Err(Failure::at(
                ExitCode::Validation,
                "create_failed",
                "Could not create the entity",
                relative,
            ));
        }
        Err(reason) => {
            return Err(Failure::at(
                ExitCode::Validation,
                "create_failed",
                if reason.is_empty() {
                    "Could not create the entity".to_owned()
                } else {
                    reason
                },
                relative,
            ));
        }
    };
    if !asset.is_empty() && !request.name.is_empty() {
        rename_node(
            &mut context.open_document_mut(handle).document,
            added,
            &request.name,
        );
    }
    out.set("address", format_address(&relative, added, Guid::NONE));
    out.set(
        "name",
        node_name(context.open_document(handle).document.content(), added),
    );
    Ok(saved(context, handle, out, "Create Entity"))
}

/// Creates an entity, optionally with one component.
fn entity_create(context: &mut Context, call: &Invocation) -> OpResult {
    finish(create(context, call))
}

/// Deletes a node and its subtree.
fn delete(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let relative = relative_path(context, site.handle);
    let mut out = Value::object();
    out.set("document", relative.as_str());
    out.set("address", format_address(&relative, site.node, Guid::NONE));
    if context.options().dry_run {
        return Ok(dry_run(out, "Delete"));
    }
    remove_nodes(
        &mut context.open_document_mut(site.handle).document,
        &[site.node],
        "Delete",
    );
    Ok(saved(context, site.handle, out, "Delete"))
}

/// Deletes a node and its subtree.
fn entity_delete(context: &mut Context, call: &Invocation) -> OpResult {
    finish(delete(context, call))
}

/// Renames a node.
fn rename(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    read_address(call.argument(0), false)?;
    let wanted = call.argument(1);
    if wanted.is_empty() {
        return Err(Failure::new(
            ExitCode::Usage,
            "missing_argument",
            "entity rename needs a name",
        ));
    }
    let site = locate_node(context, call.argument(0), false)?;
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("name", wanted);
    if context.options().dry_run {
        return Ok(dry_run(out, "Rename"));
    }
    rename_node(
        &mut context.open_document_mut(site.handle).document,
        site.node,
        wanted,
    );
    Ok(saved(context, site.handle, out, "Rename"))
}

/// Renames a node.
fn entity_rename(context: &mut Context, call: &Invocation) -> OpResult {
    finish(rename(context, call))
}

/// Moves a node under another parent.
fn reparent(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let address = read_optional_address(call.argument(0))?;
    let parent = read_optional_address(&call.option_or("parent", ""))?;
    let handle = context.document(&address.document)?;
    let node = resolve_node(context.open_document(handle), &address)?;
    let relative = relative_path(context, handle);
    let content = context.open_document(handle).document.content();
    if parent.entity.valid() && !content.has_node(parent.entity) {
        return Err(unknown_node(&relative, parent.entity));
    }
    if parent.entity.valid() && (parent.entity == node || is_ancestor(content, node, parent.entity))
    {
        return Err(Failure::at(
            ExitCode::Validation,
            "cycle",
            "A node cannot be reparented under itself",
            format_address(&relative, node, Guid::NONE),
        ));
    }
    let index_text = call.option_or("index", "");
    let index = if index_text.is_empty() {
        child_nodes(content, parent.entity).len()
    } else {
        usize::try_from(stoull(&index_text).unwrap_or(0)).unwrap_or(usize::MAX)
    };
    let mut out = Value::object();
    out.set("address", format_address(&relative, node, Guid::NONE));
    out.set("parent", parent_address(&relative, parent.entity));
    out.set("index", Value::count(index));
    if context.options().dry_run {
        return Ok(dry_run(out, "Reparent"));
    }
    move_nodes(
        &mut context.open_document_mut(handle).document,
        &[node],
        parent.entity,
        index,
    );
    Ok(saved(context, handle, out, "Reparent"))
}

/// Moves a node under another parent, keeping its place in the world.
fn entity_reparent(context: &mut Context, call: &Invocation) -> OpResult {
    finish(reparent(context, call))
}

/// Moves a node among its siblings.
fn reorder(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let index = usize::try_from(stoull(call.argument(1)).unwrap_or(0)).unwrap_or(usize::MAX);
    let parent = context
        .open_document(site.handle)
        .document
        .content()
        .node_parent(site.node);
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("index", Value::count(index));
    if context.options().dry_run {
        return Ok(dry_run(out, "Reorder"));
    }
    move_nodes(
        &mut context.open_document_mut(site.handle).document,
        &[site.node],
        parent,
        index,
    );
    Ok(saved(context, site.handle, out, "Reorder"))
}

/// Moves a node among its siblings.
fn entity_reorder(context: &mut Context, call: &Invocation) -> OpResult {
    finish(reorder(context, call))
}

/// Prints one node.
fn entity_show(context: &mut Context, call: &Invocation) -> OpResult {
    finish(show_address(context, call.argument(0)))
}

/// Reads and writes a node's local transform.
fn transform(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let relative = relative_path(context, site.handle);
    let before = node_transform(
        context.open_document(site.handle).document.content(),
        site.node,
    );
    let mut after = before;
    let mut changed = false;
    let names = ["position", "rotation", "scale"];
    let mut parts = [
        before.origin,
        euler_degrees_from_basis(&before.basis),
        voxel_math::Vec3::new(
            before.basis.x.length(),
            before.basis.y.length(),
            before.basis.z.length(),
        ),
    ];
    for (index, name) in names.iter().enumerate() {
        let text = call.option_or(name, "");
        if text.is_empty() {
            continue;
        }
        let Some(wanted) = read_vector(&text) else {
            return Err(Failure::about(
                ExitCode::Validation,
                "bad_vector",
                format!("{name} takes x,y,z"),
                format_address(&relative, site.node, Guid::NONE),
                *name,
            ));
        };
        parts[index] = wanted;
        changed = true;
    }
    if changed {
        after.origin = parts[0];
        after.basis = basis_from_euler_degrees(parts[1]);
        after.basis.x *= parts[2].x;
        after.basis.y *= parts[2].y;
        after.basis.z *= parts[2].z;
    }
    let mut out = Value::object();
    out.set("address", format_address(&relative, site.node, Guid::NONE));
    out.set(
        "transform",
        from_transform(if changed { &after } else { &before }),
    );
    if !changed {
        return Ok(fields(out));
    }
    if context.options().dry_run {
        return Ok(dry_run(out, "Transform"));
    }
    commit_node_transform(
        &mut context.open_document_mut(site.handle).document,
        site.node,
        &before,
        &after,
        "Transform",
    );
    Ok(saved(context, site.handle, out, "Transform"))
}

/// Reads and writes a node's local transform.
fn entity_transform(context: &mut Context, call: &Invocation) -> OpResult {
    finish(transform(context, call))
}
