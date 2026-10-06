//! The commands that change the asset library: reimport, move, remove and
//! folder.

use std::path::Path;

use voxel_document::{ensure_asset_meta, load_asset_meta, meta_path, move_asset};
use voxel_project::{
    ProjectTree, create_folder, ensure_state_directory, is_asset_path, is_audio_path, remove_entry,
};

use crate::command::{Context, Invocation, dry_run};
use crate::output::{ExitCode, OpResult, Value, failed_at, fields, uncaught};

/// Moves an asset with its `.meta`, journalling the move.
pub fn asset_move(context: &mut Context, call: &Invocation) -> OpResult {
    let from = call.argument(0);
    let to = call.argument(1);
    let source = context.absolute(Path::new(from));
    let target = context.absolute(Path::new(to));
    if !source.exists() {
        return failed_at(
            ExitCode::Usage,
            "no_such_asset",
            format!("{from} does not exist"),
            from,
            "",
        );
    }
    if target.exists() {
        return failed_at(
            ExitCode::Usage,
            "already_exists",
            format!("{to} already exists"),
            to,
            "",
        );
    }
    let mut out = Value::object();
    out.set("from", from);
    out.set("to", to);
    if context.options().dry_run {
        return dry_run(out, "Move Asset");
    }
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    ensure_state_directory(context.root());
    if let Err(error) = move_asset(&source, &target, Some(&context.state_directory())) {
        return failed_at(ExitCode::Operation, "move_failed", error, from, "");
    }
    context.assets().scan();
    let identity = context.assets().id_for(to);
    out.set("asset", identity.to_text());
    out.set("command", "Move Asset");
    fields(out)
}

/// Deletes an asset and its `.meta`.
pub fn asset_remove(context: &mut Context, call: &Invocation) -> OpResult {
    let relative = call.argument(0);
    let path = context.absolute(Path::new(relative));
    if !path.exists() {
        return failed_at(
            ExitCode::Usage,
            "no_such_asset",
            format!("{relative} does not exist"),
            relative,
            "",
        );
    }
    let mut out = Value::object();
    out.set("path", relative);
    out.set("meta", meta_path(&path).exists());
    if context.options().dry_run {
        return dry_run(out, "Remove Asset");
    }
    let removed = remove_entry(&path);
    if !removed.ok {
        return failed_at(
            ExitCode::Operation,
            "remove_failed",
            removed.message,
            relative,
            "",
        );
    }
    context.assets().scan();
    out.set("command", "Remove Asset");
    fields(out)
}

/// Creates a folder in the project.
pub fn asset_folder(context: &mut Context, call: &Invocation) -> OpResult {
    let relative = call.argument(0);
    let path = context.absolute(Path::new(relative));
    if path.exists() {
        return failed_at(
            ExitCode::Usage,
            "already_exists",
            format!("{relative} already exists"),
            relative,
            "",
        );
    }
    let mut out = Value::object();
    out.set("path", relative);
    if context.options().dry_run {
        return dry_run(out, "New Folder");
    }
    let made = create_folder(&path);
    if !made.ok {
        return failed_at(
            ExitCode::Operation,
            "create_failed",
            made.message,
            relative,
            "",
        );
    }
    out.set("command", "New Folder");
    fields(out)
}

/// Gives every asset file without a sidecar one and rescans the library.
fn reimport_all(context: &mut Context) -> OpResult {
    let mut out = Value::object();
    let mut tree = ProjectTree::new();
    tree.set_root(context.asset_root());
    tree.scan();
    let mut added = Value::array();
    for entry in tree.files() {
        let absolute = context.absolute(Path::new(&entry.relative));
        if !is_asset_path(&absolute) {
            continue;
        }
        match load_asset_meta(&absolute) {
            Ok(None) => added.push(Value::text(entry.relative.as_str())),
            Ok(Some(_)) => {}
            Err(problem) => return uncaught(problem),
        }
    }
    out.set("imported", added.clone());
    if context.options().dry_run {
        return dry_run(out, "Reimport");
    }
    for entry in added.items() {
        let path = context.absolute(Path::new(entry.as_text()));
        if let Err(problem) = ensure_asset_meta(&path, is_audio_path(&path)) {
            return uncaught(problem);
        }
    }
    context.assets().scan();
    out.set("assets", Value::count(context.assets().entries().len()));
    out.set("command", "Reimport");
    fields(out)
}

/// Rescans an asset, or the whole library.
pub fn asset_reimport(context: &mut Context, call: &Invocation) -> OpResult {
    let relative = call.argument(0);
    if relative.is_empty() {
        return reimport_all(context);
    }
    let path = context.absolute(Path::new(relative));
    if !path.exists() {
        return failed_at(
            ExitCode::Usage,
            "no_such_asset",
            format!("{relative} does not exist"),
            relative,
            "",
        );
    }
    let mut out = Value::object();
    out.set("path", relative);
    if context.options().dry_run {
        return dry_run(out, "Reimport");
    }
    let meta = match ensure_asset_meta(&path, is_audio_path(&path)) {
        Ok(meta) => meta,
        Err(problem) => return uncaught(problem),
    };
    context.assets().scan();
    out.set("asset", meta.id.to_text());
    out.set("command", "Reimport");
    fields(out)
}
