//! The `scene tree`, `scene show` and `scene validate` commands: a document's
//! hierarchy, its summary or one node, and its diagnostics.

use voxel_authoring::document::{NodeKind, nodes};
use voxel_document::{EntityDocument, Guid};

use super::document_checks::diagnostic_rows;
use super::targets::{finish, read_address, show_address};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, format_address, node_or_default, required,
};
use crate::output::{ExitCode, Failure, OpResult, Value, rows, tree};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    let document = || required("document", ArgumentType::Address, "A scene or prefab");
    vec![
        CommandSpec::new("scene", "tree", "Print a document's hierarchy", scene_tree)
            .with_arguments(vec![required(
                "document",
                ArgumentType::Address,
                "A scene, prefab or interface, optionally with a root entity",
            )]),
        CommandSpec::new(
            "scene",
            "show",
            "Print one node, or the document when no node is named",
            scene_show,
        )
        .with_arguments(vec![required(
            "address",
            ArgumentType::Address,
            "A document or a node",
        )]),
        CommandSpec::new(
            "scene",
            "validate",
            "Report one document's diagnostics",
            scene_validate,
        )
        .with_arguments(vec![document()]),
    ]
}

/// Lists an entity's component type keys separated by spaces.
fn component_summary(document: &EntityDocument, node: Guid) -> String {
    document
        .find_entity(node)
        .map_or_else(String::new, |entity| {
            entity
                .components
                .iter()
                .map(|record| record.kind.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
}

/// Builds the tree nodes of a node's children, recursively.
fn tree_nodes(document: &EntityDocument, relative: &str, parent: Guid) -> Value {
    let mut out = Value::array();
    for child in nodes::child_nodes(document, parent) {
        let mut node = Value::object();
        node.set("label", nodes::node_name(document, child.id));
        node.set("address", format_address(relative, child.id, Guid::NONE));
        node.set(
            "kind",
            if child.kind == NodeKind::Instance {
                "instance"
            } else {
                "entity"
            },
        );
        node.set("active", nodes::node_active(document, child.id));
        node.set("detail", component_summary(document, child.id));
        node.set("children", tree_nodes(document, relative, child.id));
        out.push(node);
    }
    out
}

/// Prints a document's hierarchy, starting from a node when the address names
/// one.
fn scene_tree(context: &mut Context, call: &Invocation) -> OpResult {
    let address = match read_address(call.argument(0), false) {
        Ok(address) => address,
        Err(problem) => return problem.into(),
    };
    let handle = match context.document(&address.document) {
        Ok(handle) => handle,
        Err(problem) => return problem.into(),
    };
    let open = context.open_document(handle);
    let root = node_or_default(open, &address);
    tree(tree_nodes(
        open.document.content(),
        &open.located.relative,
        root,
    ))
}

/// Describes a document, or one entity or instance in it.
fn scene_show(context: &mut Context, call: &Invocation) -> OpResult {
    finish(show_address(context, call.argument(0)))
}

/// Reports one document's diagnostics, failing when any is an error.
fn scene_validate(context: &mut Context, call: &Invocation) -> OpResult {
    let address = match read_address(call.argument(0), false) {
        Ok(address) => address,
        Err(problem) => return problem.into(),
    };
    let handle = match context.document(&address.document) {
        Ok(handle) => handle,
        Err(problem) => return problem.into(),
    };
    let open = context.open_document(handle);
    let relative = open.located.relative.clone();
    let out = diagnostic_rows(open.document.content(), &relative, context.registry());
    let mut result = rows(out);
    if result.value.items().iter().any(|row| {
        row.find("severity")
            .is_some_and(|found| found.as_text() == "error")
    }) {
        result.failure = Some(Failure::at(
            ExitCode::Validation,
            "document_invalid",
            format!("{relative} has errors"),
            relative,
        ));
    }
    result
}
