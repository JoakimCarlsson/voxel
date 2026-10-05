//! The `prefab` and `instance` commands: extracting, applying and unpacking
//! prefabs, and overriding properties of an instance.

use std::path::Path;

use voxel_authoring::document::{
    Command, ComponentTarget, Document, DocumentState, clear_instance_override,
    clear_instance_overrides, extracted_prefab, merge_overrides, set_instance_override,
    unpack_instance,
};
use voxel_document::Guid;
use voxel_project::{DocumentKind, create_document};

use super::describe::{PropertyTarget, from_property, parse_assignment, read_property};
use super::targets::{Site, finish, locate_node, node_address, read_address, relative_path};
use crate::command::paths::generic;
use crate::command::workspace::write_document;
use crate::command::{
    ArgumentType, CommandSpec, Context, DocumentHandle, Invocation, dry_run, format_address,
    optional_argument, required, resolve_node, saved, value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, fields};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "prefab",
            "new",
            "Create a prefab, optionally from an existing subtree",
            prefab_new,
        )
        .mutating()
        .with_arguments(vec![required(
            "path",
            ArgumentType::Path,
            "Where to create it",
        )])
        .with_options(vec![value_option(
            "from",
            ArgumentType::Address,
            "The node to extract",
        )]),
        CommandSpec::new(
            "prefab",
            "apply",
            "Write an instance's overrides back into its prefab",
            prefab_apply,
        )
        .mutating()
        .with_arguments(vec![required(
            "instance",
            ArgumentType::Address,
            "A prefab instance",
        )]),
        CommandSpec::new(
            "prefab",
            "unpack",
            "Replace an instance with the entities it stands for",
            prefab_unpack,
        )
        .mutating()
        .with_arguments(vec![required(
            "instance",
            ArgumentType::Address,
            "A prefab instance",
        )]),
        CommandSpec::new(
            "instance",
            "override",
            "Override a property inside a prefab instance",
            instance_override,
        )
        .mutating()
        .with_arguments(vec![
            required(
                "address",
                ArgumentType::Address,
                "<document>#<instance>@<entity>",
            ),
            required(
                "assignment",
                ArgumentType::Assignment,
                "<type>.<property>=<value>",
            ),
        ]),
        CommandSpec::new(
            "instance",
            "revert",
            "Drop one override, or every override on the instance",
            instance_revert,
        )
        .mutating()
        .with_arguments(vec![
            required(
                "address",
                ArgumentType::Address,
                "<document>#<instance>@<entity>",
            ),
            optional_argument("property", ArgumentType::String, "<type>.<property>"),
        ]),
    ]
}

/// Opens the prefab a prefab instance was made from.
fn instance_source(
    context: &mut Context,
    handle: DocumentHandle,
    node: Guid,
) -> Result<DocumentHandle, Failure> {
    let relative = relative_path(context, handle);
    let Some(prefab) = context
        .open_document(handle)
        .document
        .content()
        .find_instance(node)
        .map(|instance| instance.prefab.clone())
    else {
        return Err(not_an_instance(&relative, node));
    };
    let path = if prefab.asset.valid() {
        context.assets().path_for(prefab.asset).to_owned()
    } else {
        prefab.last_known_path
    };
    if path.is_empty() {
        return Err(Failure::at(
            ExitCode::Usage,
            "unknown_asset",
            "The instance points at a prefab this project does not have",
            format_address(&relative, node, Guid::NONE),
        ));
    }
    context.document(&path)
}

/// The failure for a node that is not a prefab instance.
fn not_an_instance(relative: &str, node: Guid) -> Failure {
    Failure::at(
        ExitCode::Usage,
        "not_an_instance",
        "That node is not a prefab instance",
        format_address(relative, node, Guid::NONE),
    )
}

/// Creates an empty prefab, or one extracted from a subtree.
fn new_prefab(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let relative = generic(Path::new(call.argument(0)));
    let path = context.absolute(Path::new(call.argument(0)));
    if path.exists() {
        return Err(Failure::at(
            ExitCode::Usage,
            "already_exists",
            format!("{relative} already exists"),
            relative,
        ));
    }
    let from = call.option_or("from", "");
    let mut out = Value::object();
    out.set("path", relative.as_str());
    if from.is_empty() {
        if context.options().dry_run {
            return Ok(dry_run(out, "New Prefab"));
        }
        let made = create_document(&path, DocumentKind::Prefab);
        if !made.ok {
            return Err(Failure::at(
                ExitCode::Operation,
                "create_failed",
                made.message,
                relative,
            ));
        }
        context.assets().scan();
        out.set("asset", context.assets().id_for(&relative).to_text());
        out.set("command", "New Prefab");
        return Ok(fields(out));
    }
    let site = locate_node(context, &from, true)?;
    let source = relative_path(context, site.handle);
    let asset = extracted_prefab(
        context.open_document(site.handle).document.content(),
        &[site.node],
    )
    .map_err(|reason| {
        Failure::at(
            ExitCode::Validation,
            "extract_refused",
            reason,
            format_address(&source, site.node, Guid::NONE),
        )
    })?;
    out.set("from", format_address(&source, site.node, Guid::NONE));
    out.set("entities", Value::count(asset.content.entities.len()));
    if context.options().dry_run {
        return Ok(dry_run(out, "New Prefab"));
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let document = Document::prefab(path.clone(), asset);
    let backup = context.state_directory();
    match voxel_authoring::document::save_document_file(&document, &path, Some(&backup)) {
        Ok(identity) => out.set("asset", identity.to_text()),
        Err(reason) => {
            return Err(Failure::at(
                ExitCode::Operation,
                "save_failed",
                reason,
                relative,
            ));
        }
    }
    context.assets().scan();
    out.set("command", "New Prefab");
    Ok(fields(out))
}

/// Creates a prefab, optionally from an existing subtree.
fn prefab_new(context: &mut Context, call: &Invocation) -> OpResult {
    finish(new_prefab(context, call))
}

/// Writes an instance's overrides back into its prefab.
fn apply(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let source = instance_source(context, site.handle, site.node)?;
    let instance = context
        .open_document(site.handle)
        .document
        .content()
        .find_instance(site.node)
        .cloned()
        .ok_or_else(|| not_an_instance(&relative_path(context, site.handle), site.node))?;
    let mut out = Value::object();
    out.set("address", node_address(context, site.handle, site.node));
    out.set("prefab", relative_path(context, source));
    out.set("overrides", Value::count(instance.overrides.len()));
    if context.options().dry_run {
        return Ok(dry_run(out, "Apply Prefab"));
    }
    let mut merged = context.open_document(source).document.content().clone();
    if !merge_overrides(&instance, &mut merged) {
        out.set("command", "Apply Prefab");
        return Ok(fields(out));
    }
    let next = DocumentState {
        content: merged,
        settings: context.open_document(source).document.settings().clone(),
    };
    {
        let target = context.open_document_mut(source);
        target
            .document
            .apply(Command::replace_state(next, "Apply Prefab", Guid::NONE));
        target.dirty = true;
    }
    clear_instance_overrides(
        &mut context.open_document_mut(site.handle).document,
        site.node,
    );
    if !context.deferred_saves()
        && let Some(problem) = write_document(context, source)
    {
        return Err(problem);
    }
    Ok(saved(context, site.handle, out, "Apply Prefab"))
}

/// Writes an instance's overrides back into its prefab.
fn prefab_apply(context: &mut Context, call: &Invocation) -> OpResult {
    finish(apply(context, call))
}

/// Replaces an instance with the entities it stands for.
fn unpack(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let source = instance_source(context, site.handle, site.node)?;
    let mut out = Value::object();
    out.set("document", relative_path(context, site.handle));
    out.set("prefab", relative_path(context, source));
    if context.options().dry_run {
        return Ok(dry_run(out, "Unpack Prefab"));
    }
    let content = context.open_document(source).document.content().clone();
    let outcome = unpack_instance(
        &mut context.open_document_mut(site.handle).document,
        site.node,
        &content,
    );
    let failure = |reason: String| {
        Failure::at(
            ExitCode::Validation,
            "unpack_failed",
            if reason.is_empty() {
                "Nothing to unpack".to_owned()
            } else {
                reason
            },
            node_address(context, site.handle, site.node),
        )
    };
    let added = match outcome {
        Ok(added) if !added.is_empty() => added,
        Ok(_) => return Err(failure(String::new())),
        Err(reason) => return Err(failure(reason)),
    };
    let relative = relative_path(context, site.handle);
    let mut roots = Value::array();
    for root in added {
        roots.push(Value::text(format_address(&relative, root, Guid::NONE)));
    }
    out.set("added", roots);
    Ok(saved(context, site.handle, out, "Unpack Prefab"))
}

/// Replaces an instance with the entities it stands for.
fn prefab_unpack(context: &mut Context, call: &Invocation) -> OpResult {
    finish(unpack(context, call))
}

/// The address of an instance with the entity inside the prefab it names.
fn inner_address(context: &Context, site: &Site) -> String {
    format_address(
        &relative_path(context, site.handle),
        site.node,
        site.address.instance,
    )
}

/// The failure for an address that names no entity inside the prefab.
fn no_target(context: &Context, site: &Site) -> Failure {
    Failure::at(
        ExitCode::Usage,
        "no_target",
        "Name the entity inside the prefab as <document>#<instance>@<entity>",
        node_address(context, site.handle, site.node),
    )
}

/// Overrides one property inside a prefab instance.
fn override_property(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let site = locate_node(context, call.argument(0), false)?;
    let source = instance_source(context, site.handle, site.node)?;
    if !site.address.instance.valid() {
        return Err(no_target(context, &site));
    }
    let inside = site.address.instance;
    let where_ = inner_address(context, &site);
    let Some(entity) = context
        .open_document(source)
        .document
        .content()
        .find_entity(inside)
        .cloned()
    else {
        return Err(Failure::at(
            ExitCode::Usage,
            "unknown_entity",
            format!(
                "{} has no node {}",
                relative_path(context, source),
                inside.to_text()
            ),
            where_,
        ));
    };
    let Some(assignment) = parse_assignment(call.argument(1)) else {
        return Err(Failure::about(
            ExitCode::Usage,
            "bad_assignment",
            "Write assignments as <type>.<property>=<value>",
            where_,
            call.argument(1),
        ));
    };
    let path = format!("{}.{}", assignment.component, assignment.property);
    let descriptor = context
        .registry()
        .find(&assignment.component)
        .and_then(|schema| schema.find_property(&assignment.property))
        .cloned();
    let Some(descriptor) = descriptor else {
        return Err(Failure::about(
            ExitCode::Validation,
            "unknown_property",
            format!("No property is named {path}"),
            where_,
            path,
        ));
    };
    let Some(component) = entity.find_component(&assignment.component) else {
        return Err(Failure::about(
            ExitCode::Validation,
            "no_such_component",
            format!("That entity has no {}", assignment.component),
            where_,
            assignment.component.as_str(),
        ));
    };
    let place = PropertyTarget {
        component: assignment.component.clone(),
        address: where_.clone(),
    };
    let value = read_property(context.assets(), &descriptor, &place, &assignment.text)?;
    let mut out = Value::object();
    out.set("address", where_);
    out.set("property", path);
    out.set("value", from_property(&value));
    if context.options().dry_run {
        return Ok(dry_run(out, "Override"));
    }
    set_instance_override(
        &mut context.open_document_mut(site.handle).document,
        site.node,
        &ComponentTarget {
            entity: inside,
            component: component.id,
        },
        &assignment.property,
        &value,
    );
    Ok(saved(context, site.handle, out, "Override"))
}

/// Overrides a property inside a prefab instance.
fn instance_override(context: &mut Context, call: &Invocation) -> OpResult {
    finish(override_property(context, call))
}

/// Drops one override, or every override of an instance.
fn revert(context: &mut Context, call: &Invocation) -> Result<OpResult, Failure> {
    let address = read_address(call.argument(0), false)?;
    let handle = context.document(&address.document)?;
    let node = resolve_node(context.open_document(handle), &address)?;
    let relative = relative_path(context, handle);
    let Some(instance) = context
        .open_document(handle)
        .document
        .content()
        .find_instance(node)
        .cloned()
    else {
        return Err(not_an_instance(&relative, node));
    };
    let mut out = Value::object();
    out.set("address", format_address(&relative, node, Guid::NONE));
    let property = call.argument(1);
    if property.is_empty() {
        out.set("reverted", Value::count(instance.overrides.len()));
        if context.options().dry_run {
            return Ok(dry_run(out, "Revert Override"));
        }
        clear_instance_overrides(&mut context.open_document_mut(handle).document, node);
        return Ok(saved(context, handle, out, "Revert Override"));
    }
    let Some((_, name)) = property.rsplit_once('.') else {
        return Err(Failure::about(
            ExitCode::Usage,
            "bad_property",
            "Write the property as <type>.<property>",
            format_address(&relative, node, Guid::NONE),
            property,
        ));
    };
    if !address.instance.valid() {
        return Err(Failure::at(
            ExitCode::Usage,
            "no_target",
            "Name the entity inside the prefab as <document>#<instance>@<entity>",
            format_address(&relative, node, Guid::NONE),
        ));
    }
    let component = instance
        .overrides
        .iter()
        .filter(|value| value.entity == address.instance && value.property == name)
        .map(|value| value.component)
        .next_back()
        .unwrap_or(Guid::NONE);
    if !component.valid() {
        return Err(Failure::about(
            ExitCode::Usage,
            "no_such_override",
            "That property is not overridden",
            format_address(&relative, node, address.instance),
            property,
        ));
    }
    out.set("property", property);
    if context.options().dry_run {
        return Ok(dry_run(out, "Revert Override"));
    }
    clear_instance_override(
        &mut context.open_document_mut(handle).document,
        node,
        &ComponentTarget {
            entity: address.instance,
            component,
        },
        name,
    );
    Ok(saved(context, handle, out, "Revert Override"))
}

/// Drops one override, or every override on the instance.
fn instance_revert(context: &mut Context, call: &Invocation) -> OpResult {
    finish(revert(context, call))
}
