//! The authoring call: one entry point over the open documents of the editor,
//! selected by an operation code, until the editor itself is Rust.
//!
//! The request is a byte stream in the layout of `document_layout` and `wire`,
//! the answer is written into a caller-owned buffer as `call::answer`
//! describes, and a failure is a message the caller raises as
//! `std::runtime_error`. A list of open documents and a session server live on
//! this side because the server polls the list; each is named by a token, and
//! a document is named by a stable identifier within its list that survives
//! the closing and reordering of the others.
//!
//! Every answer that carries a record writes it as a document of one record, so
//! one layout covers entities, instances and component records alike.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use voxel_authoring::document::{
    Command, ComponentTarget, Document, DocumentChange, DocumentKind, DocumentList, DocumentState,
    ReloadOutcome, Selection, changed_on_disk, load_document, reload_document, save_document_file,
};
use voxel_authoring::registry::Registry as ComponentRegistry;
use voxel_document::{
    AssetReference, ComponentRecord, EntityDocument, EntityRecord, Guid, PrefabInstanceRecord,
    SchemaSet,
};

use super::authoring_edit;
use super::authoring_session;
use super::buffer::Buffer;
use super::call;
use super::document_layout::{get_document, get_scene, get_schemas, put_document, put_scene};
use super::registry::Registry;
use super::wire::{Reader, Writer};

/// Describes the list: the index of the current document and every identifier
/// in tab order.
const OP_LIST_LAYOUT: u32 = 0;
/// Appends a document built from its parts.
const OP_LIST_ADD: u32 = 1;
/// Appends a new empty document of a kind.
const OP_LIST_CREATE_DOC: u32 = 2;
/// Loads a document from disk and appends it.
const OP_LIST_LOAD: u32 = 3;
/// Moves a document out of another list and appends it.
const OP_LIST_ADOPT: u32 = 4;
/// Closes a document.
const OP_LIST_CLOSE_DOC: u32 = 5;
/// Makes a document current.
const OP_LIST_SET_CURRENT: u32 = 6;
/// Finds the document saved at a path.
const OP_LIST_FIND: u32 = 7;

/// Describes a document: its metadata, and its content when it changed.
const OP_DOC_SNAPSHOT: u32 = 20;
/// Sets the file path.
const OP_DOC_SET_PATH: u32 = 21;
/// Sets the asset identity.
const OP_DOC_SET_ASSET: u32 = 22;
/// Records the file timestamp of the last save or load.
const OP_DOC_SET_SAVED_AT: u32 = 23;
/// Marks the current history position as saved.
const OP_DOC_MARK_SAVED: u32 = 24;
/// Runs a command through the history.
const OP_DOC_APPLY: u32 = 25;
/// Undoes the latest command.
const OP_DOC_UNDO: u32 = 26;
/// Redoes the latest undone command.
const OP_DOC_REDO: u32 = 27;
/// Overwrites an entity record without an undo entry.
const OP_DOC_PREVIEW_ENTITY: u32 = 28;
/// Overwrites an instance record without an undo entry.
const OP_DOC_PREVIEW_INSTANCE: u32 = 29;
/// Replaces the selection with one node.
const OP_SEL_SET: u32 = 30;
/// Adds a node to the selection.
const OP_SEL_ADD: u32 = 31;
/// Removes a node from the selection.
const OP_SEL_REMOVE: u32 = 32;
/// Toggles a node in the selection.
const OP_SEL_TOGGLE: u32 = 33;
/// Clears the selection.
const OP_SEL_CLEAR: u32 = 34;
/// Takes the strongest change noted since the last take.
const OP_DOC_TAKE_CHANGE: u32 = 35;
/// Takes the node to focus.
const OP_DOC_TAKE_FOCUS: u32 = 36;
/// Notes a change.
const OP_DOC_NOTE_CHANGE: u32 = 37;
/// Serialises the document to its file format.
const OP_DOC_TEXT: u32 = 38;
/// Writes the document to a file with its sidecar.
const OP_DOC_SAVE_FILE: u32 = 39;
/// Reloads the document when its file changed.
const OP_DOC_RELOAD: u32 = 40;
/// Tells whether a file's timestamp differs from a recorded one.
const OP_CHANGED_ON_DISK: u32 = 41;

/// The wire code of a set-entity command.
const COMMAND_SET_ENTITY: u8 = 0;
/// The wire code of a set-instance command.
const COMMAND_SET_INSTANCE: u8 = 1;
/// The wire code of a replace-state command.
const COMMAND_REPLACE_STATE: u8 = 2;
/// The wire code of a set-settings command.
const COMMAND_SET_SETTINGS: u8 = 3;

/// One list of open documents with the identity bookkeeping the boundary adds.
pub(super) struct OpenList {
    /// The open documents.
    pub(super) list: DocumentList,
    /// The identifier of each document, in tab order.
    ids: Vec<u64>,
    /// The revision of each document's content, in tab order.
    revisions: Vec<u64>,
    /// The identifier the next document takes.
    next_id: u64,
    /// The revision the next change takes.
    next_revision: u64,
}

impl OpenList {
    /// Creates an empty list.
    fn new() -> Self {
        Self {
            list: DocumentList::default(),
            ids: Vec::new(),
            revisions: Vec::new(),
            next_id: 1,
            next_revision: 1,
        }
    }

    /// Gives an identifier to every document added behind the bookkeeping's
    /// back, as the session server does.
    pub(super) fn sync(&mut self) {
        while self.ids.len() < self.list.len() {
            let revision = self.fresh_revision();
            self.ids.push(self.next_id);
            self.next_id += 1;
            self.revisions.push(revision);
        }
    }

    /// A revision no content has had.
    fn fresh_revision(&mut self) -> u64 {
        let revision = self.next_revision;
        self.next_revision += 1;
        revision
    }

    /// Marks the content of every document as changed.
    pub(super) fn touch_all(&mut self) {
        for index in 0..self.revisions.len() {
            let revision = self.fresh_revision();
            self.revisions[index] = revision;
        }
    }

    /// The tab position of a document.
    fn index_of(&self, id: u64) -> Result<usize, String> {
        self.ids
            .iter()
            .position(|candidate| *candidate == id)
            .ok_or_else(|| "no such document".to_owned())
    }

    /// The revision of a document's content.
    pub(super) fn revision_of(&self, id: u64) -> Result<u64, String> {
        Ok(self.revisions[self.index_of(id)?])
    }

    /// A document, read only.
    pub(super) fn document(&self, id: u64) -> Result<&Document, String> {
        let index = self.index_of(id)?;
        self.list
            .at(index)
            .ok_or_else(|| "no such document".to_owned())
    }

    /// A document whose metadata, selection or pending notes change but whose
    /// content does not.
    fn inspect(&mut self, id: u64) -> Result<&mut Document, String> {
        let index = self.index_of(id)?;
        self.list
            .at_mut(index)
            .ok_or_else(|| "no such document".to_owned())
    }

    /// A document whose content may change; its revision moves on.
    pub(super) fn edit(&mut self, id: u64) -> Result<&mut Document, String> {
        let index = self.index_of(id)?;
        let revision = self.fresh_revision();
        self.revisions[index] = revision;
        self.list
            .at_mut(index)
            .ok_or_else(|| "no such document".to_owned())
    }

    /// Appends a document and returns its identifier.
    fn append(&mut self, document: Document) -> u64 {
        self.list.add(document);
        self.sync();
        self.ids.last().copied().unwrap_or(0)
    }

    /// Removes a document.
    fn close(&mut self, id: u64) -> Result<(), String> {
        let index = self.index_of(id)?;
        self.list.close(index);
        self.ids.remove(index);
        self.revisions.remove(index);
        Ok(())
    }
}

/// The live lists of open documents.
static LISTS: Registry<Mutex<OpenList>> = Registry::new();

/// Locks a mutex, taking the data of a poisoned one.
pub(super) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The list a token names.
pub(super) fn list_of(token: u64) -> Result<Arc<Mutex<OpenList>>, String> {
    LISTS
        .get(token)
        .ok_or_else(|| "no such document list".to_owned())
}

/// Locks a list after giving identifiers to the documents added behind its
/// back.
pub(super) fn lock_synced(list: &Mutex<OpenList>) -> MutexGuard<'_, OpenList> {
    let mut guard = locked(list);
    guard.sync();
    guard
}

/// Runs a function on a document whose content may change.
pub(super) fn with_edit<T>(
    list: u64,
    document: u64,
    operation: impl FnOnce(&mut Document) -> Result<T, String>,
) -> Result<T, String> {
    let list = list_of(list)?;
    let mut open = lock_synced(&list);
    operation(open.edit(document)?)
}

/// Runs a function on a document whose content does not change.
fn with_inspect<T>(
    list: u64,
    document: u64,
    operation: impl FnOnce(&mut Document) -> Result<T, String>,
) -> Result<T, String> {
    let list = list_of(list)?;
    let mut open = lock_synced(&list);
    operation(open.inspect(document)?)
}

/// The nanoseconds since the epoch a file time travels as; zero means unknown.
pub(super) fn time_nanos(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX)
        })
}

/// The file time a count of nanoseconds names; zero or less is the epoch,
/// which means unknown.
pub(super) fn nanos_time(nanos: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_nanos(u64::try_from(nanos).unwrap_or(0))
}

/// A document kind from its wire code.
fn kind_of(code: u8) -> Result<DocumentKind, String> {
    match code {
        0 => Ok(DocumentKind::Scene),
        1 => Ok(DocumentKind::Prefab),
        2 => Ok(DocumentKind::Ui),
        other => Err(format!("unknown document kind {other}")),
    }
}

/// The wire code of a document kind.
const fn kind_code(kind: DocumentKind) -> u8 {
    match kind {
        DocumentKind::Scene => 0,
        DocumentKind::Prefab => 1,
        DocumentKind::Ui => 2,
    }
}

/// The wire code of a change.
pub(super) const fn change_code(change: DocumentChange) -> u8 {
    match change {
        DocumentChange::None => 0,
        DocumentChange::Node => 1,
        DocumentChange::Structure => 2,
    }
}

/// A change from its wire code.
pub(super) fn change_of(code: u8) -> Result<DocumentChange, String> {
    match code {
        0 => Ok(DocumentChange::None),
        1 => Ok(DocumentChange::Node),
        2 => Ok(DocumentChange::Structure),
        other => Err(format!("unknown document change {other}")),
    }
}

/// Appends a record as a document of one entity.
pub(super) fn put_entity_record(out: &mut Writer, entity: &EntityRecord) -> Result<(), String> {
    put_document(
        out,
        &EntityDocument {
            entities: vec![entity.clone()],
            instances: Vec::new(),
        },
    )
}

/// Reads a record written by [`put_entity_record`].
pub(super) fn get_entity_record(input: &mut Reader<'_>) -> Result<EntityRecord, String> {
    get_document(input)?
        .entities
        .into_iter()
        .next()
        .ok_or_else(|| "the request holds no entity".to_owned())
}

/// Reads a component the caller carries as an entity of one component.
pub(super) fn get_component_record(input: &mut Reader<'_>) -> Result<ComponentRecord, String> {
    get_entity_record(input)?
        .components
        .into_iter()
        .next()
        .ok_or_else(|| "the request holds no component".to_owned())
}

/// Appends an instance as a document of one instance.
pub(super) fn put_instance_record(
    out: &mut Writer,
    instance: &PrefabInstanceRecord,
) -> Result<(), String> {
    put_document(
        out,
        &EntityDocument {
            entities: Vec::new(),
            instances: vec![instance.clone()],
        },
    )
}

/// Reads an instance written by [`put_instance_record`].
pub(super) fn get_instance_record(input: &mut Reader<'_>) -> Result<PrefabInstanceRecord, String> {
    get_document(input)?
        .instances
        .into_iter()
        .next()
        .ok_or_else(|| "the request holds no instance".to_owned())
}

/// Reads component descriptions as the registry edits are checked against.
pub(super) fn get_registry(input: &mut Reader<'_>) -> Result<SchemaSet, String> {
    let mut registry = ComponentRegistry::empty();
    for schema in get_schemas(input)? {
        registry.add(schema);
    }
    Ok(registry.schema_set().clone())
}

/// Reads a run of identifiers.
pub(super) fn get_guids(input: &mut Reader<'_>) -> Result<Vec<Guid>, String> {
    let count = input.count()?;
    let mut guids = Vec::with_capacity(count);
    for _ in 0..count {
        guids.push(input.guid()?);
    }
    Ok(guids)
}

/// Appends a run of identifiers.
pub(super) fn put_guids(out: &mut Writer, guids: &[Guid]) -> Result<(), String> {
    out.len(guids.len())?;
    for guid in guids {
        out.guid(*guid);
    }
    Ok(())
}

/// Reads the address of a component.
pub(super) fn get_target(input: &mut Reader<'_>) -> Result<ComponentTarget, String> {
    Ok(ComponentTarget {
        entity: input.guid()?,
        component: input.guid()?,
    })
}

/// Reads a reference to an asset.
pub(super) fn get_asset_reference(input: &mut Reader<'_>) -> Result<AssetReference, String> {
    Ok(AssetReference {
        asset: input.guid()?,
        last_known_path: input.str()?,
    })
}

/// Appends a selection: the nodes in order, then the primary node.
fn put_selection(out: &mut Writer, selection: &Selection) -> Result<(), String> {
    put_guids(out, selection.nodes())?;
    out.guid(selection.primary());
    Ok(())
}

/// Appends a document's metadata, its history and its selection, and its
/// content when the caller's copy is out of date.
fn put_snapshot(
    out: &mut Writer,
    document: &Document,
    revision: u64,
    known: u64,
) -> Result<(), String> {
    out.u64(revision);
    out.u8(kind_code(document.kind()));
    out.str(&document.path().to_string_lossy())?;
    out.guid(document.asset());
    out.str(&document.title())?;
    out.str(&document.tab_label())?;
    out.bool(document.modified());
    out.i64(time_nanos(document.saved_at()));
    let history = document.history();
    out.bool(history.can_undo());
    out.bool(history.can_redo());
    out.str(history.undo_name())?;
    out.str(history.redo_name())?;
    out.u64(history.depth() as u64);
    put_selection(out, document.selection())?;
    out.bool(revision != known);
    if revision != known {
        put_state(out, document)?;
    }
    Ok(())
}

/// Appends a document's content and settings, with its asset identity.
fn put_state(out: &mut Writer, document: &Document) -> Result<(), String> {
    put_scene(out, &document.as_scene())
}

/// Reads a command.
fn get_command(input: &mut Reader<'_>) -> Result<Command, String> {
    match input.u8()? {
        COMMAND_SET_ENTITY => {
            let before = get_entity_record(input)?;
            let after = get_entity_record(input)?;
            let name = input.str()?;
            let change = change_of(input.u8()?)?;
            Ok(Command::set_entity(before, after, name, change))
        }
        COMMAND_SET_INSTANCE => {
            let before = get_instance_record(input)?;
            let after = get_instance_record(input)?;
            let name = input.str()?;
            let change = change_of(input.u8()?)?;
            Ok(Command::set_instance(before, after, name, change))
        }
        COMMAND_REPLACE_STATE => {
            let scene = get_scene(input)?;
            let name = input.str()?;
            let focus = input.guid()?;
            Ok(Command::replace_state(
                DocumentState {
                    content: scene.content,
                    settings: scene.settings,
                },
                name,
                focus,
            ))
        }
        COMMAND_SET_SETTINGS => {
            let scene = get_scene(input)?;
            let name = input.str()?;
            Ok(Command::set_settings(scene.settings, name))
        }
        other => Err(format!("unknown command {other}")),
    }
}

/// An optional path from the request; empty means none.
fn optional_path(text: &str) -> Option<&Path> {
    (!text.is_empty()).then(|| Path::new(text))
}

/// Runs the operations on a list.
fn dispatch_list(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_LIST_LAYOUT..=OP_LIST_FIND).contains(&op) {
        return Ok(false);
    }
    let target = list_of(list)?;
    match op {
        OP_LIST_LAYOUT => {
            let open = lock_synced(&target);
            out.u32(u32::try_from(open.list.current_index()).unwrap_or(0));
            out.len(open.ids.len())?;
            for id in &open.ids {
                out.u64(*id);
            }
        }
        OP_LIST_ADD => {
            let kind = kind_of(input.u8()?)?;
            let path = PathBuf::from(input.str()?);
            let scene = get_scene(input)?;
            let document = Document::new(
                kind,
                path,
                DocumentState {
                    content: scene.content,
                    settings: scene.settings,
                },
                scene.id,
            );
            out.u64(lock_synced(&target).append(document));
        }
        OP_LIST_CREATE_DOC => {
            let kind = kind_of(input.u8()?)?;
            let mut open = lock_synced(&target);
            open.list.create(kind);
            open.sync();
            out.u64(open.ids.last().copied().unwrap_or(0));
        }
        OP_LIST_LOAD => {
            let document = load_document(Path::new(&input.str()?))?;
            out.u64(lock_synced(&target).append(document));
        }
        OP_LIST_ADOPT => {
            let id = input.u64()?;
            if subject == list {
                return Err("a document cannot move into its own list".to_owned());
            }
            let source = list_of(subject)?;
            let document = {
                let mut open = lock_synced(&source);
                let document = open.document(id)?.clone();
                open.close(id)?;
                document
            };
            out.u64(lock_synced(&target).append(document));
        }
        OP_LIST_CLOSE_DOC => lock_synced(&target).close(subject)?,
        OP_LIST_SET_CURRENT => {
            let mut open = lock_synced(&target);
            let index = open.index_of(subject)?;
            open.list.set_current(index);
        }
        OP_LIST_FIND => {
            let path = PathBuf::from(input.str()?);
            let open = lock_synced(&target);
            out.u64(
                open.list
                    .find(&path)
                    .and_then(|index| open.ids.get(index).copied())
                    .unwrap_or(0),
            );
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on one document.
fn dispatch_document(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_DOC_SNAPSHOT..=OP_CHANGED_ON_DISK).contains(&op) {
        return Ok(false);
    }
    match op {
        OP_DOC_SNAPSHOT => {
            let known = input.u64()?;
            let target = list_of(list)?;
            let open = lock_synced(&target);
            put_snapshot(
                out,
                open.document(subject)?,
                open.revision_of(subject)?,
                known,
            )?;
        }
        OP_DOC_SET_PATH => {
            let path = PathBuf::from(input.str()?);
            with_inspect(list, subject, |document| {
                document.set_path(path);
                Ok(())
            })?;
        }
        OP_DOC_SET_ASSET => {
            let asset = input.guid()?;
            with_inspect(list, subject, |document| {
                document.set_asset(asset);
                Ok(())
            })?;
        }
        OP_DOC_SET_SAVED_AT => {
            let stamp = nanos_time(input.i64()?);
            with_inspect(list, subject, |document| {
                document.set_saved_at(stamp);
                Ok(())
            })?;
        }
        OP_DOC_MARK_SAVED => with_inspect(list, subject, |document| {
            document.mark_saved();
            Ok(())
        })?,
        OP_DOC_APPLY => {
            let command = get_command(input)?;
            with_edit(list, subject, |document| {
                document.apply(command);
                Ok(())
            })?;
        }
        OP_DOC_UNDO => with_edit(list, subject, |document| {
            document.undo();
            Ok(())
        })?,
        OP_DOC_REDO => with_edit(list, subject, |document| {
            document.redo();
            Ok(())
        })?,
        OP_DOC_PREVIEW_ENTITY => {
            let id = input.guid()?;
            let value = get_entity_record(input)?;
            let target = list_of(list)?;
            let mut open = lock_synced(&target);
            open.edit(subject)?.preview_entity(id, &value);
            out.u64(open.revision_of(subject)?);
        }
        OP_DOC_PREVIEW_INSTANCE => {
            let id = input.guid()?;
            let value = get_instance_record(input)?;
            let target = list_of(list)?;
            let mut open = lock_synced(&target);
            open.edit(subject)?.preview_instance(id, &value);
            out.u64(open.revision_of(subject)?);
        }
        OP_SEL_SET | OP_SEL_ADD | OP_SEL_REMOVE | OP_SEL_TOGGLE | OP_SEL_CLEAR => {
            let node = if op == OP_SEL_CLEAR {
                Guid::NONE
            } else {
                input.guid()?
            };
            let target = list_of(list)?;
            let mut open = lock_synced(&target);
            let selection = open.inspect(subject)?.selection_mut();
            match op {
                OP_SEL_SET => selection.set(node),
                OP_SEL_ADD => selection.add(node),
                OP_SEL_REMOVE => selection.remove(node),
                OP_SEL_TOGGLE => selection.toggle(node),
                _ => selection.clear(),
            }
            put_selection(out, selection)?;
        }
        OP_DOC_TAKE_CHANGE => out.u8(change_code(with_inspect(list, subject, |document| {
            Ok(document.take_change())
        })?)),
        OP_DOC_TAKE_FOCUS => out.guid(with_inspect(list, subject, |document| {
            Ok(document.take_focus())
        })?),
        OP_DOC_NOTE_CHANGE => {
            let change = change_of(input.u8()?)?;
            with_inspect(list, subject, |document| {
                document.note_change(change);
                Ok(())
            })?;
        }
        OP_DOC_TEXT => {
            let target = list_of(list)?;
            let open = lock_synced(&target);
            out.bytes
                .extend_from_slice(open.document(subject)?.text().as_bytes());
        }
        OP_DOC_SAVE_FILE => {
            let path = input.str()?;
            let backup = input.str()?;
            let target = list_of(list)?;
            let open = lock_synced(&target);
            out.guid(save_document_file(
                open.document(subject)?,
                Path::new(&path),
                optional_path(&backup),
            )?);
        }
        OP_DOC_RELOAD => {
            let reload = with_edit(list, subject, |document| Ok(reload_document(document)))?;
            out.u8(match reload.outcome {
                ReloadOutcome::Unchanged => 0,
                ReloadOutcome::Reloaded => 1,
                ReloadOutcome::Conflict => 2,
                ReloadOutcome::Failed => 3,
            });
            out.str(&reload.message)?;
        }
        OP_CHANGED_ON_DISK => {
            let path = input.str()?;
            let opened_at = nanos_time(input.i64()?);
            out.bool(changed_on_disk(Path::new(&path), opened_at));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs one operation over its request.
fn dispatch(op: u32, list: u64, subject: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = Reader::new(request);
    let mut out = Writer::default();
    let known = dispatch_list(op, list, subject, &mut input, &mut out)?
        || dispatch_document(op, list, subject, &mut input, &mut out)?
        || authoring_edit::dispatch(op, list, subject, &mut input, &mut out)?
        || authoring_session::dispatch(op, list, subject, &mut input, &mut out)?;
    if !known {
        return Err(format!("unknown authoring operation {op}"));
    }
    if !input.finished() {
        return Err("authoring request has trailing bytes".to_owned());
    }
    Ok(out.bytes)
}

/// Creates an empty list of open documents and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_authoring_list_create() -> u64 {
    LISTS.insert(Mutex::new(OpenList::new()))
}

/// Drops a list of open documents with every document in it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_authoring_list_close(list: u64) {
    LISTS.remove(list);
}

/// Creates a stopped session server and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_authoring_server_create() -> u64 {
    authoring_session::create_server()
}

/// Drops a session server, stopping it and removing its session file.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_authoring_server_close(server: u64) {
    authoring_session::close_server(server);
}

/// Runs an authoring operation.
///
/// Returns a [`Status`](super::status::Status) as an `int32_t`; see
/// [`call::answer`] for the buffer protocol. `list` names the list of open
/// documents an operation acts on, and `subject` the document of that list, the
/// source list of an adoption or the session server, according to the
/// operation; the others ignore them.
///
/// # Safety
///
/// - `input` must be valid for reads of `length` bytes, or `length` must be
///   zero, in which case `input` may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `input` or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_authoring_call(
    op: u32,
    list: u64,
    subject: u64,
    input: *const u8,
    length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller's guarantees are exactly those `answer` requires.
    unsafe {
        call::answer("authoring", input, length, output, message, |request| {
            dispatch(op, list, subject, request)
        })
    }
}
