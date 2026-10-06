//! The `component` commands: listing the registry and an entity's components,
//! adding, removing, setting and resetting them.

use voxel_authoring::document::components::{find_component_by_id, set_property};
use voxel_authoring::document::{
    Command, ComponentTarget, DocumentChange, added_component, removed_component, reset_component,
};
use voxel_authoring::registry::Registry;
use voxel_document::{ComponentRecord, ComponentSource, EntityRecord, Guid};

use voxel_project::AssetIndex;

use super::describe::{
    PropertyTarget, describe_component, describe_component_type, from_property, parse_assignment,
    read_property,
};
use super::targets::{Site, finish, locate_node, node_address};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, choice_option, dry_run, flag_option, many,
    required, saved, value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, fields, rows};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "component",
            "types",
            "The component registry, including the project's own types",
            component_types,
        )
        .with_options(vec![
            value_option(
                "category",
                ArgumentType::String,
                "Only types in this category",
            ),
            choice_option("source", "Only engine or game types", &["engine", "game"]),
        ]),
        CommandSpec::new(
            "component",
            "list",
            "The components on one entity",
            component_list,
        )
        .with_arguments(vec![required(
            "entity",
            ArgumentType::Address,
            "An entity address",
        )]),
        CommandSpec::new(
            "component",
            "add",
            "Add a component, pulling in its prerequisites",
            component_add,
        )
        .mutating()
        .with_arguments(vec![
            required("entity", ArgumentType::Address, "An entity address"),
            required("type", ArgumentType::String, "A component type key"),
        ]),
        CommandSpec::new(
            "component",
            "remove",
            "Remove a component",
            component_remove,
        )
        .mutating()
        .with_arguments(vec![
            required("entity", ArgumentType::Address, "An entity address"),
            required(
                "type",
                ArgumentType::String,
                "A component type key or component Guid",
            ),
        ])
        .with_options(vec![flag_option(
            "with-dependents",
            "Also remove the components that need it",
        )]),
        CommandSpec::new(
            "component",
            "set",
            "Write component properties",
            component_set,
        )
        .mutating()
        .with_arguments(vec![
            required("entity", ArgumentType::Address, "An entity address"),
            many(
                "assignment",
                ArgumentType::Assignment,
                "<type>.<property>=<value>",
            ),
        ]),
        CommandSpec::new(
            "component",
            "reset",
            "Put a component's properties back to their defaults",
            component_reset,
        )
        .mutating()
        .with_arguments(vec![
            required("entity", ArgumentType::Address, "An entity address"),
            required(
                "type",
                ArgumentType::String,
                "A component type key or component Guid",
            ),
        ]),
    ]
}

/// Lists the registered component types.
fn component_types(context: &mut Context, call: &Invocation) -> OpResult {
    let filter = call.option_or("category", "");
    let source = call.option_or("source", "");
    let mut out = Value::array();
    for schema in context.registry().types() {
        if !filter.is_empty() && schema.category != filter {
            continue;
        }
        let origin = if schema.source == ComponentSource::Game {
            "game"
        } else {
            "engine"
        };
        if !source.is_empty() && source != origin {
            continue;
        }
        out.push(describe_component_type(schema));
    }
    rows(out)
}

/// Lists the components on one entity.
fn component_list(context: &mut Context, call: &Invocation) -> OpResult {
    finish(list(context, call))
}

/// Describes each component of the entity an address names.
fn list(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let mut out = Value::array();
    let content = context.open_document(site.handle).document.content();
    if let Some(entity) = content.find_entity(site.node) {
        for record in &entity.components {
            out.push(describe_component(record, context.registry()));
        }
    }
    Ok(rows(out))
}

/// The entity an address names, or the failure for a prefab instance, which has
/// no components of its own.
fn entity_of(context: &Context, site: &Site) -> Result<EntityRecord, Failure> {
    context
        .open_document(site.handle)
        .document
        .content()
        .find_entity(site.node)
        .cloned()
        .ok_or_else(|| {
            Failure::at(
                ExitCode::Usage,
                "not_an_entity",
                "A prefab instance has no components of its own",
                node_address(context, site.handle, site.node),
            )
        })
}

/// Finds an entity's component by identity or by type key.
fn component_of<'a>(entity: &'a EntityRecord, key: &str) -> Option<&'a ComponentRecord> {
    match Guid::from_text(key) {
        Some(identity) => find_component_by_id(entity, identity),
        None => entity.find_component(key),
    }
}

/// The failure for an entity that holds no such component.
fn no_such_component(context: &Context, site: &Site, key: &str) -> Failure {
    Failure::about(
        ExitCode::Usage,
        "no_such_component",
        format!("This entity has no {key}"),
        node_address(context, site.handle, site.node),
        key,
    )
}

/// The failure for an add or remove the rules refuse.
fn refused(context: &Context, site: &Site, reason: String, key: &str) -> Failure {
    Failure::about(
        ExitCode::Validation,
        "component_refused",
        reason,
        node_address(context, site.handle, site.node),
        key,
    )
}

/// Names the component types an edit changed as an array of text.
fn changed_types(changed: &[String]) -> Value {
    let mut out = Value::array();
    for entry in changed {
        out.push(Value::text(entry.as_str()));
    }
    out
}

/// Adds a component and its missing prerequisites.
fn add(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), true)?;
    let key = call.argument(1);
    let Some(schema) = context.registry().find(key) else {
        return Err(Failure::about(
            ExitCode::Validation,
            "unknown_component_type",
            format!("No component type is named {key}"),
            node_address(context, site.handle, site.node),
            key,
        ));
    };
    let record = entity_of(context, &site)?;
    let edit = added_component(&record, schema, context.registry().schema_set())
        .map_err(|reason| refused(context, &site, reason, key))?;
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("added", changed_types(&edit.changed));
    if let Some(made) = edit.entity.find_component(key) {
        out.set("component", made.id.to_text());
        out.set("type", key);
    }
    if context.options().dry_run {
        return Ok(dry_run(out, "Add Component"));
    }
    context
        .open_document_mut(site.handle)
        .document
        .apply(Command::set_entity(
            record,
            edit.entity,
            "Add Component",
            DocumentChange::Structure,
        ));
    Ok(saved(context, site.handle, out, "Add Component"))
}

/// Adds a component, pulling in its prerequisites.
fn component_add(context: &mut Context, call: &Invocation) -> OpResult {
    finish(add(context, call))
}

/// Removes a component, and its dependents when asked.
fn remove(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), true)?;
    let key = call.argument(1);
    let record = context
        .open_document(site.handle)
        .document
        .content()
        .find_entity(site.node)
        .cloned();
    let component = record
        .as_ref()
        .and_then(|entity| component_of(entity, key))
        .map(|component| component.id);
    let (Some(record), Some(component)) = (record, component) else {
        return Err(no_such_component(context, &site, key));
    };
    let edit = removed_component(
        &record,
        component,
        context.registry().schema_set(),
        call.flag("with-dependents"),
    )
    .map_err(|reason| refused(context, &site, reason, key))?;
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("removed", changed_types(&edit.changed));
    if context.options().dry_run {
        return Ok(dry_run(out, "Remove Component"));
    }
    context
        .open_document_mut(site.handle)
        .document
        .apply(Command::set_entity(
            record,
            edit.entity,
            "Remove Component",
            DocumentChange::Structure,
        ));
    Ok(saved(context, site.handle, out, "Remove Component"))
}

/// Removes a component.
fn component_remove(context: &mut Context, call: &Invocation) -> OpResult {
    finish(remove(context, call))
}

/// Writes the assignments to a copy of the entity; returns the properties
/// written, keyed `type.property`.
fn assign(
    registry: &Registry,
    assets: &AssetIndex,
    address: &str,
    call: &Invocation,
    after: &mut EntityRecord,
) -> Result<Value, Failure> {
    let mut written = Value::object();
    for index in 1..call.count() {
        let text = call.argument(index);
        let Some(assignment) = parse_assignment(text) else {
            return Err(Failure::about(
                ExitCode::Usage,
                "bad_assignment",
                "Write assignments as <type>.<property>=<value>",
                address,
                text,
            ));
        };
        let path = format!("{}.{}", assignment.component, assignment.property);
        let Some(schema) = registry.find(&assignment.component) else {
            return Err(Failure::about(
                ExitCode::Validation,
                "unknown_component_type",
                format!("No component type is named {}", assignment.component),
                address,
                assignment.component.as_str(),
            ));
        };
        let Some(descriptor) = schema.find_property(&assignment.property) else {
            return Err(Failure::about(
                ExitCode::Validation,
                "unknown_property",
                format!("{} has no property {}", schema.label, assignment.property),
                address,
                path,
            ));
        };
        let Some(target) = after
            .components
            .iter_mut()
            .find(|entry| entry.kind == assignment.component)
        else {
            return Err(Failure::about(
                ExitCode::Validation,
                "no_such_component",
                format!("This entity has no {}", assignment.component),
                address,
                assignment.component.as_str(),
            ));
        };
        let place = PropertyTarget {
            component: assignment.component.clone(),
            address: address.to_owned(),
        };
        let value = read_property(assets, descriptor, &place, &assignment.text)?;
        written.set(path, from_property(&value));
        set_property(target, &assignment.property, value);
    }
    Ok(written)
}

/// Writes component properties.
fn set(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), true)?;
    let record = entity_of(context, &site)?;
    let mut after = record.clone();
    let address = node_address(context, site.handle, site.node);
    let bench = context.workbench(site.handle);
    let written = assign(bench.registry, bench.assets, &address, call, &mut after)?;
    let mut out = Value::object();
    out.set("address", address);
    out.set("properties", written);
    if context.options().dry_run {
        return Ok(dry_run(out, "Set Property"));
    }
    if after == record {
        return Ok(fields(out));
    }
    context
        .open_document_mut(site.handle)
        .document
        .apply(Command::set_entity(
            record,
            after,
            "Set Property",
            DocumentChange::Node,
        ));
    Ok(saved(context, site.handle, out, "Set Property"))
}

/// Writes component properties.
fn component_set(context: &mut Context, call: &Invocation) -> OpResult {
    finish(set(context, call))
}

/// Puts a component's properties back to their defaults.
fn reset(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), true)?;
    let key = call.argument(1);
    let component = context
        .open_document(site.handle)
        .document
        .content()
        .find_entity(site.node)
        .and_then(|entity| component_of(entity, key))
        .map(|component| (component.id, component.kind.clone()));
    let Some((identity, kind)) = component else {
        return Err(no_such_component(context, &site, key));
    };
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("type", kind);
    if context.options().dry_run {
        return Ok(dry_run(out, "Reset Component"));
    }
    let bench = context.workbench(site.handle);
    reset_component(
        &mut bench.open.document,
        bench.registry.schema_set(),
        &ComponentTarget {
            entity: site.node,
            component: identity,
        },
    );
    Ok(saved(context, site.handle, out, "Reset Component"))
}

/// Puts a component's properties back to their defaults.
fn component_reset(context: &mut Context, call: &Invocation) -> OpResult {
    finish(reset(context, call))
}
