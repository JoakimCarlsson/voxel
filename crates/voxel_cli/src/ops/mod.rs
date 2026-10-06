//! The commands, one module per group of nouns.
//!
//! A group module exports `pub fn commands() -> Vec<CommandSpec>` and the
//! functions its commands run, `fn(&mut Context, &Invocation) -> OpResult`.
//! To add a group, declare the module here and add one line to `collected` in
//! `command/table.rs`; the place its commands take in the listing is fixed by
//! `ORDER` in that file, which already names every command of the tool.
//!
//! What a mutating command works with:
//!
//! - `Context::document(spec)` opens a document by project-relative path or
//!   asset identity and returns a `DocumentHandle`; `Context::workbench` lends
//!   the registry, the asset index and the open document together.
//! - An edit is a `voxel_authoring::document` command applied through
//!   `Document::apply`, so history, selection and change tracking stay as the
//!   editor has them.
//! - `dry_run(fields, "Command Name")` is the result under `--dry-run`, and
//!   `saved(context, handle, fields, "Command Name")` marks the document edited
//!   and writes it, or sends it to the attached editor, unless saves are
//!   deferred for a batch.
//! - `Context::options().dry_run` is the flag, and `Context::session()` is the
//!   attached editor, if any.
//! - `describe` turns values, properties, component types and nodes into the
//!   `Value` trees the result shapes carry; `lock` is the project lock the
//!   dispatcher takes for a mutating command; `process` runs child processes.

pub mod animation;
pub mod apply;
pub mod asset;
pub mod asset_edit;
pub mod asset_text;
pub mod component;
pub mod describe;
pub mod diagnostics;
pub mod diff;
pub mod document_checks;
pub mod entity;
pub mod help;
pub mod launch;
pub mod lock;
pub mod numbers;
pub mod particles;
pub mod prefab;
pub mod process;
pub mod profile;
pub mod project;
pub mod revision;
pub mod scene;
pub mod session;
pub mod settings;
pub mod targets;
pub mod validate;
