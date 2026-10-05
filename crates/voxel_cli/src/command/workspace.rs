//! Documents opened for editing and the steps every mutating command shares:
//! loading, fetching from an attached editor, saving, resolving nodes, and the
//! results of a dry run and a saved edit.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use voxel_authoring::document::{
    Document, changed_on_disk, load_document as read_document, nodes, read_document_text,
    save_document_file,
};
use voxel_authoring::session::{Request, ask_session};
use voxel_document::{Guid, SceneSettings};
use voxel_project::{EntryKind, entry_kind_of};

use super::address::{Address, Located, format_address, resolve_document};
use super::context::{Context, DocumentHandle};
use crate::output::{ExitCode, Failure, OpResult, Value, fields};

/// A document loaded for editing together with its location and unsaved state.
#[derive(Debug)]
pub struct OpenDocument {
    /// Where the document lives.
    pub located: Located,
    /// The document with its history.
    pub document: Document,
    /// The file stamp seen when the document was opened.
    pub opened_at: SystemTime,
    /// The label the edit is filed under in an attached editor.
    pub label: String,
    /// Whether the document has edits that were not written.
    pub dirty: bool,
}

/// Loads a document from disk by project-relative path or asset identity.
pub fn load_document(context: &mut Context, spec: &str) -> Result<OpenDocument, Failure> {
    let located = resolve_document(context, spec)?;
    let stamp = std::fs::metadata(&located.path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    match read_document(&located.path) {
        Ok(mut document) => {
            document.set_saved_at(stamp);
            Ok(OpenDocument {
                located,
                document,
                opened_at: stamp,
                label: String::new(),
                dirty: false,
            })
        }
        Err(reason) => Err(Failure::at(
            ExitCode::Document,
            "document_rejected",
            reason,
            located.relative,
        )),
    }
}

/// Fetches a document's current text from the attached editor.
pub fn fetch_document(context: &Context, located: &Located) -> Result<OpenDocument, Failure> {
    let refused = |message: String| {
        Failure::at(
            ExitCode::NoSession,
            "session_refused",
            message,
            located.relative.clone(),
        )
    };
    let Some(session) = context.session() else {
        return Err(refused("No editor session is attached".to_owned()));
    };
    let request = Request::Document {
        path: located.relative.clone(),
    };
    let reply = ask_session(session, &request);
    if !reply.ok {
        return Err(refused(reply.error));
    }
    let Some(text) = reply.value.find("text") else {
        return Err(refused("The editor sent no document".to_owned()));
    };
    let kind = located.kind;
    match read_document_text(kind, text.as_str().unwrap_or(""), &SceneSettings::default()) {
        Ok(state) => Ok(OpenDocument {
            located: located.clone(),
            document: Document::new(kind, located.path.clone(), state, Guid::NONE),
            opened_at: SystemTime::UNIX_EPOCH,
            label: String::new(),
            dirty: false,
        }),
        Err(reason) => Err(Failure::at(
            ExitCode::Document,
            "document_rejected",
            reason,
            located.relative.clone(),
        )),
    }
}

/// Sends a document's text to the attached editor as one undoable edit.
fn send_document(context: &mut Context, handle: DocumentHandle) -> Option<Failure> {
    let (relative, label, text) = {
        let open = context.open_document(handle);
        (
            open.located.relative.clone(),
            open.label.clone(),
            open.document.text(),
        )
    };
    let session = context.session()?;
    let reply = ask_session(session, &Request::apply(&relative, &label, &text));
    if !reply.ok {
        return Some(Failure::at(
            ExitCode::NoSession,
            "session_refused",
            reply.error,
            relative,
        ));
    }
    context.open_document_mut(handle).dirty = false;
    None
}

/// Saves a document to disk, or sends it to the attached editor; the dirty flag
/// is cleared on success.
pub fn write_document(context: &mut Context, handle: DocumentHandle) -> Option<Failure> {
    if context.session().is_some() {
        return send_document(context, handle);
    }
    let (path, relative, opened_at) = {
        let open = context.open_document(handle);
        (
            open.located.path.clone(),
            open.located.relative.clone(),
            open.opened_at,
        )
    };
    if changed_on_disk(&path, opened_at) {
        return Some(Failure::at(
            ExitCode::Document,
            "changed_on_disk",
            format!("{relative} changed on disk since this command opened it"),
            relative,
        ));
    }
    context.ensure_state_directory();
    let backup = context.state_directory();
    let open = context.open_document_mut(handle);
    match save_document_file(&open.document, &path, Some(&backup)) {
        Ok(identity) => {
            open.document.set_asset(identity);
            open.document.mark_saved();
        }
        Err(reason) => {
            return Some(Failure::at(
                ExitCode::Operation,
                "save_failed",
                reason,
                relative,
            ));
        }
    }
    let stamp = std::fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    open.opened_at = stamp;
    open.document.set_saved_at(stamp);
    open.dirty = false;
    None
}

/// Checks that an address names an entity of the document and returns its
/// identity.
pub fn resolve_node(open: &OpenDocument, address: &Address) -> Result<Guid, Failure> {
    if !address.entity.valid() {
        return Err(Failure::at(
            ExitCode::Usage,
            "no_entity",
            "This command needs an entity address",
            format_address(&open.located.relative, Guid::NONE, Guid::NONE),
        ));
    }
    if !nodes::find_node(open.document.content(), address.entity).valid() {
        return Err(Failure::at(
            ExitCode::Usage,
            "unknown_entity",
            format!(
                "{} has no node {}",
                open.located.relative,
                address.entity.to_text()
            ),
            format_address(&open.located.relative, address.entity, Guid::NONE),
        ));
    }
    Ok(address.entity)
}

/// The entity an address names when it exists in the document, otherwise unset.
pub fn node_or_default(open: &OpenDocument, address: &Address) -> Guid {
    if address.entity.valid() && nodes::find_node(open.document.content(), address.entity).valid() {
        address.entity
    } else {
        Guid::NONE
    }
}

/// An asset's project-relative and absolute paths.
#[derive(Clone, Debug)]
pub struct AssetFile {
    /// The path relative to the asset root.
    pub relative: String,
    /// The absolute path.
    pub absolute: PathBuf,
}

/// The kind an asset file must have, with the error key and noun used when it
/// does not.
#[derive(Clone, Copy, Debug)]
pub struct AssetKindCheck {
    /// The required kind.
    pub kind: EntryKind,
    /// The error key of a mismatch.
    pub error: &'static str,
    /// The noun in the mismatch message.
    pub noun: &'static str,
}

/// Resolves an asset path or identity to an existing file of the required kind.
pub fn locate_asset_file(
    context: &mut Context,
    wanted: &str,
    check: &AssetKindCheck,
) -> Result<AssetFile, Failure> {
    let mut relative = wanted.to_owned();
    if let Some(identity) = Guid::from_text(wanted) {
        relative = context.assets().path_for(identity).to_owned();
    }
    if relative.is_empty() {
        return Err(Failure::at(
            ExitCode::Usage,
            "unknown_asset",
            format!("No asset in this project is {wanted}"),
            wanted,
        ));
    }
    let absolute = context.absolute(Path::new(&relative));
    if !absolute.exists() {
        return Err(Failure::at(
            ExitCode::Usage,
            "no_such_asset",
            format!("{relative} does not exist"),
            relative,
        ));
    }
    if entry_kind_of(&absolute) != check.kind {
        return Err(Failure::at(
            ExitCode::Usage,
            check.error,
            format!("{relative} is not {}", check.noun),
            relative,
        ));
    }
    Ok(AssetFile { relative, absolute })
}

/// Builds the result of a command run with `--dry-run`: the fields the command
/// would report, marked as a dry run.
pub fn dry_run(mut result: Value, command: &str) -> OpResult {
    result.set("command", command);
    result.set("dry_run", true);
    fields(result)
}

/// Marks a document edited and saves it unless saves are deferred, reporting the
/// fields or the save failure.
pub fn saved(
    context: &mut Context,
    handle: DocumentHandle,
    mut result: Value,
    command: &str,
) -> OpResult {
    {
        let open = context.open_document_mut(handle);
        open.label = command.to_owned();
        open.dirty = true;
    }
    result.set("command", command);
    if !context.deferred_saves()
        && let Some(problem) = write_document(context, handle)
    {
        return problem.into();
    }
    fields(result)
}
