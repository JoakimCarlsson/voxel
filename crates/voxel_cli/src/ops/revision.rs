//! The `status` and `conflicts` commands: what the working tree changed, and
//! the documents a merge left unresolved, as document changes.

use std::path::Path;

use voxel_authoring::document::document_kind_of;
use voxel_document::meta_path;
use voxel_project::is_asset_path;

use super::diff::{append, compare_revision, document_diff, no_git, read_revision};
use super::process::{git_available, git_prefix, run_git};
use crate::command::{ArgumentType, CommandSpec, Context, Invocation, value_option};
use crate::output::{ExitCode, OpResult, Value, failed, rows};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "status",
            "",
            "What the working tree changed, as document changes",
            project_status,
        )
        .with_options(vec![value_option(
            "revision",
            ArgumentType::String,
            "The revision to compare against",
        )]),
        CommandSpec::new(
            "conflicts",
            "",
            "Documents a merge left unresolved, each side against base",
            merge_conflicts,
        ),
    ]
}

/// Splits text into lines, trimming trailing spaces and carriage returns and
/// dropping empty lines.
fn lines_of(text: &str) -> Vec<String> {
    text.split('\n')
        .map(|line| line.trim_end_matches(['\r', ' ']).to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Whether a path is a scene, prefab or interface.
fn is_document(path: &str) -> bool {
    path.ends_with(".scene") || path.ends_with(".prefab") || path.ends_with(".ui")
}

/// Removes the project's directory within the git work tree from a path.
fn without_prefix<'a>(path: &'a str, prefix: &str) -> &'a str {
    if prefix.is_empty() {
        path
    } else {
        path.strip_prefix(prefix).unwrap_or(path)
    }
}

/// Describes one line of `git status --porcelain`: its state and path, whether
/// it is a document that still exists, and its sidecar pairing when it is an
/// asset.
fn status_row(
    context: &Context,
    line: &str,
    prefix: &str,
    listing: &str,
) -> Option<(Value, Option<String>)> {
    let state = line.get(..2)?;
    let mut path = line.get(3..)?;
    if line.len() < 4 {
        return None;
    }
    if let Some(arrow) = path.find(" -> ") {
        path = &path[arrow + 4..];
    }
    let path = without_prefix(path, prefix);
    let mut row = Value::object();
    row.set("state", state);
    row.set("path", path);
    let absolute = context.absolute(Path::new(path));
    if is_asset_path(&absolute) && !path.ends_with(".meta") {
        let sidecar = format!("{path}.meta");
        let listed = listing.contains(&sidecar);
        let exists = meta_path(&absolute).exists();
        let fresh = state.contains('A') || state == "??";
        row.set(
            "meta",
            if exists && (!fresh || listed) {
                "paired"
            } else {
                "unpaired"
            },
        );
    }
    let changed = is_document(path) && state != "D " && state != " D";
    Some((row, changed.then(|| path.to_owned())))
}

/// Reports the files the working tree changed, then the document changes of
/// the ones that are documents.
fn project_status(context: &mut Context, call: &Invocation) -> OpResult {
    if !git_available(context.root()) {
        return no_git().into();
    }
    let status = run_git(context.root(), &["status", "--porcelain", "--", "."]);
    if !status.ok() {
        return failed(ExitCode::Operation, "git_failed", status.output);
    }
    let prefix = git_prefix(context.root());
    let mut out = Value::array();
    let mut changed = Vec::new();
    for line in lines_of(&status.output) {
        if let Some((row, document)) = status_row(context, &line, &prefix, &status.output) {
            out.push(row);
            changed.extend(document);
        }
    }
    let revision = call.option_or("revision", "HEAD");
    let mut differences = Value::array();
    for path in changed {
        if let Ok(found) = compare_revision(context, &path, &revision) {
            append(&mut differences, &found);
        }
    }
    append(&mut out, &differences);
    rows(out)
}

/// Appends the changes of one side of a conflicted document against its base.
fn append_side(
    out: &mut Value,
    context: &Context,
    sides: (&voxel_document::EntityDocument, &str),
    path: &str,
    other: &voxel_document::EntityDocument,
) {
    let (base, name) = sides;
    for change in document_diff(context.registry(), path, base, other).items() {
        let mut tagged = change.clone();
        tagged.set("side", name);
        out.push(tagged);
    }
}

/// Lists the documents a merge left unresolved, each side against the base.
fn merge_conflicts(context: &mut Context, _call: &Invocation) -> OpResult {
    if !git_available(context.root()) {
        return no_git().into();
    }
    let unresolved = run_git(
        context.root(),
        &["diff", "--name-only", "--diff-filter=U", "--", "."],
    );
    if !unresolved.ok() {
        return failed(ExitCode::Operation, "git_failed", unresolved.output);
    }
    let prefix = git_prefix(context.root());
    let mut out = Value::array();
    for line in lines_of(&unresolved.output) {
        let path = without_prefix(&line, &prefix);
        let mut row = Value::object();
        row.set("change", "conflict");
        row.set("address", path);
        row.set(
            "detail",
            if is_document(path) {
                "document"
            } else {
                "file"
            },
        );
        out.push(row);
        if !is_document(path) {
            continue;
        }
        let kind = document_kind_of(Path::new(path));
        let Ok((base, _)) = read_revision(context.root(), &format!(":1:{prefix}{path}"), kind)
        else {
            continue;
        };
        for (name, stage) in [("ours", ":2:"), ("theirs", ":3:")] {
            if let Ok((other, _)) =
                read_revision(context.root(), &format!("{stage}{prefix}{path}"), kind)
            {
                append_side(&mut out, context, (&base, name), path, &other);
            }
        }
    }
    rows(out)
}
