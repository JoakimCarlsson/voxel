//! The `diff` command and the comparison of two versions of a document: nodes
//! added, removed and changed, component and property changes, prefab instance
//! overrides and scene settings.

use std::path::Path;

use voxel_authoring::document::{DocumentKind, find_component_by_id, nodes, read_document_text};
use voxel_authoring::registry::Registry;
use voxel_document::{
    EntityDocument, EntityRecord, Guid, PrefabInstanceRecord, PropertyOverride, SceneSettings,
    find_override,
};

use super::describe::{from_transform, property_text};
use super::document_checks::property_of;
use super::process::run_git;
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, format_address, optional_argument, required,
    value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, rows, write_json};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "diff",
            "",
            "Compare two documents, or one against a revision",
            diff_documents,
        )
        .with_arguments(vec![
            required("document", ArgumentType::Address, "A scene or prefab"),
            optional_argument(
                "other",
                ArgumentType::Address,
                "A second document to compare with",
            ),
        ])
        .with_options(vec![value_option(
            "revision",
            ArgumentType::String,
            "The revision to compare against",
        )]),
    ]
}

/// One row of a diff.
#[derive(Default)]
struct Change {
    /// What kind of change it is.
    change: &'static str,
    /// The address of the node.
    address: String,
    /// What changed.
    detail: String,
    /// The earlier value.
    before: String,
    /// The later value.
    after: String,
}

/// Appends a change as a row.
fn add_change(out: &mut Value, change: Change) {
    let mut row = Value::object();
    row.set("change", change.change);
    row.set("address", change.address);
    row.set("detail", change.detail);
    row.set("before", change.before);
    row.set("after", change.after);
    out.push(row);
}

/// Names a property for display, falling back to `type.key` when it is
/// unregistered.
fn property_label(registry: &Registry, kind: &str, key: &str) -> String {
    let found = registry.find(kind);
    match found.and_then(|schema| schema.find_property(key).map(|property| (schema, property))) {
        Some((schema, property)) => format!("{} {}", schema.label, property.label),
        None => format!("{kind}.{key}"),
    }
}

/// The text a boolean is shown as.
const fn flag_text(flag: bool) -> &'static str {
    if flag { "true" } else { "false" }
}

/// Appends the component additions, removals and property changes of one
/// entity.
fn diff_components(
    out: &mut Value,
    registry: &Registry,
    address: &str,
    before: &EntityRecord,
    after: &EntityRecord,
) {
    for old in &before.components {
        let Some(now) = find_component_by_id(after, old.id) else {
            add_change(
                out,
                Change {
                    change: "component removed",
                    address: address.to_owned(),
                    detail: old.kind.clone(),
                    ..Change::default()
                },
            );
            continue;
        };
        if old.enabled != now.enabled {
            add_change(
                out,
                Change {
                    change: "component enabled",
                    address: address.to_owned(),
                    detail: old.kind.clone(),
                    before: flag_text(old.enabled).to_owned(),
                    after: flag_text(now.enabled).to_owned(),
                },
            );
        }
        for entry in &old.properties {
            let label = property_label(registry, &old.kind, &entry.key);
            match property_of(now, &entry.key) {
                None => add_change(
                    out,
                    Change {
                        change: "property removed",
                        address: address.to_owned(),
                        detail: label,
                        before: property_text(&entry.value),
                        ..Change::default()
                    },
                ),
                Some(value) if *value != entry.value => add_change(
                    out,
                    Change {
                        change: "property",
                        address: address.to_owned(),
                        detail: label,
                        before: property_text(&entry.value),
                        after: property_text(value),
                    },
                ),
                Some(_) => {}
            }
        }
        for entry in &now.properties {
            if property_of(old, &entry.key).is_none() {
                add_change(
                    out,
                    Change {
                        change: "property added",
                        address: address.to_owned(),
                        detail: property_label(registry, &now.kind, &entry.key),
                        after: property_text(&entry.value),
                        ..Change::default()
                    },
                );
            }
        }
    }
    for now in &after.components {
        if find_component_by_id(before, now.id).is_none() {
            add_change(
                out,
                Change {
                    change: "component added",
                    address: address.to_owned(),
                    detail: now.kind.clone(),
                    ..Change::default()
                },
            );
        }
    }
}

/// Names an override by its entity and property.
fn override_key(value: &PropertyOverride) -> String {
    format!("{} {}", value.entity.to_text(), value.property)
}

/// Appends the override additions, removals and changes of one prefab
/// instance.
fn diff_overrides(
    out: &mut Value,
    address: &str,
    before: &PrefabInstanceRecord,
    after: &PrefabInstanceRecord,
) {
    for old in &before.overrides {
        match find_override(after, old.entity, old.component, &old.property) {
            None => add_change(
                out,
                Change {
                    change: "override removed",
                    address: address.to_owned(),
                    detail: override_key(old),
                    before: property_text(&old.value),
                    ..Change::default()
                },
            ),
            Some(now) if now.value != old.value => add_change(
                out,
                Change {
                    change: "override",
                    address: address.to_owned(),
                    detail: override_key(old),
                    before: property_text(&old.value),
                    after: property_text(&now.value),
                },
            ),
            Some(_) => {}
        }
    }
    for now in &after.overrides {
        if find_override(before, now.entity, now.component, &now.property).is_none() {
            add_change(
                out,
                Change {
                    change: "override added",
                    address: address.to_owned(),
                    detail: override_key(now),
                    after: property_text(&now.value),
                    ..Change::default()
                },
            );
        }
    }
}

/// The text of a node's parent, empty for a root.
fn parent_text(document: &EntityDocument, node: Guid) -> String {
    let parent = document.node_parent(node);
    if parent.valid() {
        parent.to_text()
    } else {
        String::new()
    }
}

/// Appends the changes of one node present in both versions.
fn diff_node(
    out: &mut Value,
    registry: &Registry,
    relative: &str,
    versions: (&EntityDocument, &EntityDocument),
    node: Guid,
) {
    let (before, after) = versions;
    let address = format_address(relative, node, Guid::NONE);
    let name = |change, was: String, now: String| Change {
        change,
        address: address.clone(),
        before: was,
        after: now,
        ..Change::default()
    };
    if nodes::node_name(before, node) != nodes::node_name(after, node) {
        add_change(
            out,
            name(
                "renamed",
                nodes::node_name(before, node).to_owned(),
                nodes::node_name(after, node).to_owned(),
            ),
        );
    }
    if before.node_parent(node) != after.node_parent(node) {
        add_change(
            out,
            name(
                "reparented",
                parent_text(before, node),
                parent_text(after, node),
            ),
        );
    }
    if nodes::node_sibling_index(before, node) != nodes::node_sibling_index(after, node) {
        add_change(
            out,
            name(
                "reordered",
                nodes::node_sibling_index(before, node).to_string(),
                nodes::node_sibling_index(after, node).to_string(),
            ),
        );
    }
    if nodes::node_active(before, node) != nodes::node_active(after, node) {
        add_change(
            out,
            name(
                "active",
                flag_text(nodes::node_active(before, node)).to_owned(),
                flag_text(nodes::node_active(after, node)).to_owned(),
            ),
        );
    }
    if nodes::node_transform(before, node) != nodes::node_transform(after, node) {
        add_change(
            out,
            name(
                "transform",
                write_json(&from_transform(&nodes::node_transform(before, node)), false),
                write_json(&from_transform(&nodes::node_transform(after, node)), false),
            ),
        );
    }
    if let (Some(was), Some(now)) = (before.find_entity(node), after.find_entity(node)) {
        diff_components(out, registry, &address, was, now);
        return;
    }
    if let (Some(was), Some(now)) = (before.find_instance(node), after.find_instance(node)) {
        diff_overrides(out, &address, was, now);
    }
}

/// Lists the differences between two versions of a document's entities and
/// prefab instances as rows of change, address, detail, before and after.
pub fn document_diff(
    registry: &Registry,
    relative: &str,
    before: &EntityDocument,
    after: &EntityDocument,
) -> Value {
    let mut out = Value::array();
    for node in nodes::node_order(before) {
        if !after.has_node(node.id) {
            add_change(
                &mut out,
                Change {
                    change: "removed",
                    address: format_address(relative, node.id, Guid::NONE),
                    detail: nodes::node_name(before, node.id).to_owned(),
                    ..Change::default()
                },
            );
        }
    }
    for node in nodes::node_order(after) {
        if !before.has_node(node.id) {
            add_change(
                &mut out,
                Change {
                    change: "added",
                    address: format_address(relative, node.id, Guid::NONE),
                    detail: nodes::node_name(after, node.id).to_owned(),
                    ..Change::default()
                },
            );
            continue;
        }
        diff_node(&mut out, registry, relative, (before, after), node.id);
    }
    out
}

/// Reports whether two scene settings differ: one settings row, or none when
/// they are equal.
pub fn settings_diff(relative: &str, before: &SceneSettings, after: &SceneSettings) -> Value {
    let mut out = Value::array();
    if before != after {
        add_change(
            &mut out,
            Change {
                change: "settings",
                address: relative.to_owned(),
                ..Change::default()
            },
        );
    }
    out
}

/// Reads a document as stored in a git revision, such as `HEAD:path` or
/// `:2:path`; the entities and the settings the revision holds, or the reason
/// it cannot be read.
pub fn read_revision(
    root: &Path,
    spec: &str,
    kind: DocumentKind,
) -> Result<(EntityDocument, SceneSettings), String> {
    let shown = run_git(root, &["show", spec]);
    if !shown.ok() {
        return Err(if shown.output.is_empty() {
            format!("git show {spec} failed")
        } else {
            shown.output
        });
    }
    read_document_text(kind, &shown.output, &SceneSettings::default())
        .map(|state| (state.content, state.settings))
}

/// Appends every row of one array to another.
pub fn append(out: &mut Value, more: &Value) {
    for row in more.items() {
        out.push(row.clone());
    }
}

/// Compares two open documents, or one against a revision of itself.
fn diff_documents(context: &mut Context, call: &Invocation) -> OpResult {
    let first = call.argument(0);
    let second = call.argument(1);
    let mut out = Value::array();
    if !second.is_empty() {
        let left = match context.document(first) {
            Ok(handle) => {
                let open = context.open_document(handle);
                (
                    open.document.content().clone(),
                    open.document.settings().clone(),
                )
            }
            Err(problem) => return problem.into(),
        };
        let handle = match context.document(second) {
            Ok(handle) => handle,
            Err(problem) => return problem.into(),
        };
        let open = context.open_document(handle);
        append(
            &mut out,
            &document_diff(context.registry(), second, &left.0, open.document.content()),
        );
        append(
            &mut out,
            &settings_diff(second, &left.1, open.document.settings()),
        );
        return rows(out);
    }
    if !super::process::git_available(context.root()) {
        return no_git().into();
    }
    let revision = call.option_or("revision", "HEAD");
    match compare_revision(context, first, &revision) {
        Ok(changes) => rows(changes),
        Err(problem) => problem.into(),
    }
}

/// The failure for a project outside a git work tree.
pub fn no_git() -> Failure {
    Failure::new(
        ExitCode::Operation,
        "no_git",
        "This project is not in a git work tree",
    )
}

/// Diffs a document's committed revision against its current content.
pub fn compare_revision(
    context: &mut Context,
    relative: &str,
    revision: &str,
) -> Result<Value, Failure> {
    let prefix = super::process::git_prefix(context.root());
    let relative_to_root = format!(
        "{prefix}{}",
        context.relative_of(&context.absolute(Path::new(relative)))
    );
    let kind = voxel_authoring::document::document_kind_of(Path::new(relative));
    let spec = format!("{revision}:{relative_to_root}");
    let (before, before_settings) = read_revision(context.root(), &spec, kind)
        .map_err(|error| Failure::at(ExitCode::Document, "revision_unreadable", error, relative))?;
    let handle = context.document(relative)?;
    let open = context.open_document(handle);
    let mut out = Value::array();
    append(
        &mut out,
        &document_diff(
            context.registry(),
            relative,
            &before,
            open.document.content(),
        ),
    );
    if kind == DocumentKind::Scene {
        append(
            &mut out,
            &settings_diff(relative, &before_settings, open.document.settings()),
        );
    }
    Ok(out)
}
