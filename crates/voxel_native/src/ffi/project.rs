//! The project call: one entry point over projects and their assets, selected
//! by an operation code, and the project trees and asset indexes it works on.
//!
//! The request is a byte stream in the layout of `wire`, the answer is written
//! into a caller-owned buffer as `call::answer` describes, and a failure is a
//! message the caller raises as `std::runtime_error`. A tree or an index is
//! named by a token its `create` call returns; the operations that act on one
//! take it as `handle` and ignore it otherwise.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use voxel_project::{
    AssetIndex, BehaviorRequest, BuildStep, DocumentKind, Outcome, ProjectTree, TreeChange,
    add_behavior, behavior_source, build_steps, class_name, create_document, create_folder,
    create_project, ensure_state_directory, entry_kind_of, file_stem, is_asset_path,
    is_ignored_directory, is_ignored_relative, load_project, project_binary, project_schema_path,
    recipes, remove_entry, save_project, type_key,
};

use super::buffer::Buffer;
use super::call;
use super::document_layout::{get_project, put_project};
use super::registry::Registry;
use super::wire::{Reader, Writer};

/// Classifies a path by its extension.
const OP_ENTRY_KIND: u32 = 0;
/// Tells whether a path has an asset extension.
const OP_IS_ASSET: u32 = 1;
/// Tells whether a directory name is ignored.
const OP_IGNORED_DIRECTORY: u32 = 2;
/// Tells whether a relative path lies in an ignored directory.
const OP_IGNORED_RELATIVE: u32 = 3;
/// Creates a folder.
const OP_CREATE_FOLDER: u32 = 4;
/// Creates an empty document.
const OP_CREATE_DOCUMENT: u32 = 5;
/// Deletes a file or folder.
const OP_REMOVE_ENTRY: u32 = 6;
/// Reads a project's settings file.
const OP_LOAD_PROJECT: u32 = 7;
/// Writes a project's settings file.
const OP_SAVE_PROJECT: u32 = 8;
/// Creates a project from the template.
const OP_CREATE_PROJECT: u32 = 9;
/// Creates the editor state directory.
const OP_ENSURE_STATE: u32 = 10;
/// Resolves the game executable and its schema path.
const OP_PROJECT_PATHS: u32 = 11;
/// Lists the steps that build a project.
const OP_BUILD_STEPS: u32 = 12;
/// Lists the behaviour recipes.
const OP_RECIPES: u32 = 13;
/// Generates a behaviour's source text.
const OP_BEHAVIOR_SOURCE: u32 = 14;
/// Writes a behaviour source and lists it in the project.
const OP_ADD_BEHAVIOR: u32 = 15;
/// Derives the class name, file stem and type key of a behaviour name.
const OP_BEHAVIOR_NAMES: u32 = 16;
/// Points a tree at a root.
const OP_TREE_SET_ROOT: u32 = 20;
/// Rebuilds a tree's listing.
const OP_TREE_RESCAN: u32 = 21;
/// Takes the changes ready on a tree.
const OP_TREE_CHANGES: u32 = 22;
/// Lists a tree's files and folders.
const OP_TREE_LISTING: u32 = 23;
/// Tells whether a tree's watch is active.
const OP_TREE_WATCHING: u32 = 24;
/// Points an index at a root.
const OP_INDEX_SET_ROOT: u32 = 30;
/// Rebuilds an index from disk.
const OP_INDEX_SCAN: u32 = 31;
/// Adds an entry to an index.
const OP_INDEX_ADD: u32 = 32;
/// Finds the path of an identity.
const OP_INDEX_PATH_FOR: u32 = 33;
/// Finds the identity of a path.
const OP_INDEX_ID_FOR: u32 = 34;
/// Lists an index's entries and duplicates.
const OP_INDEX_LISTING: u32 = 35;

/// The live project trees.
static TREES: Registry<Mutex<ProjectTree>> = Registry::new();
/// The live asset indexes.
static INDEXES: Registry<Mutex<AssetIndex>> = Registry::new();

/// Locks a mutex, taking the data of a poisoned one.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Appends an outcome.
fn put_outcome(out: &mut Writer, outcome: &Outcome) -> Result<(), String> {
    out.bool(outcome.ok);
    out.str(&outcome.message)
}

/// Appends the changes of a tree.
fn put_changes(out: &mut Writer, changes: &[TreeChange]) -> Result<(), String> {
    out.len(changes.len())?;
    for change in changes {
        out.u8(change.kind as u8);
        out.str(&change.relative)?;
        out.u8(change.entry_kind as u8);
    }
    Ok(())
}

/// Appends the entries of one list of a tree.
fn put_entries(out: &mut Writer, entries: &[voxel_project::Entry]) -> Result<(), String> {
    out.len(entries.len())?;
    for entry in entries {
        out.str(&entry.relative)?;
        out.u8(entry.kind as u8);
    }
    Ok(())
}

/// Appends a build step.
fn put_step(out: &mut Writer, step: &BuildStep) -> Result<(), String> {
    out.str(&step.executable)?;
    out.len(step.arguments.len())?;
    for argument in &step.arguments {
        out.str(argument)?;
    }
    out.str(&step.working_directory.to_string_lossy())?;
    out.str(&step.description)?;
    out.str(&step.failure_message)
}

/// Reads a behaviour request.
fn get_behavior_request(input: &mut Reader<'_>) -> Result<BehaviorRequest, String> {
    let name = input.str()?;
    let type_key = input.str()?;
    let directory = input.str()?;
    let count = input.count()?;
    let mut recipes = Vec::with_capacity(count);
    for _ in 0..count {
        recipes.push(input.str()?);
    }
    Ok(BehaviorRequest {
        name,
        type_key,
        directory,
        recipes,
    })
}

/// The tree a token names.
fn tree_of(handle: u64) -> Result<std::sync::Arc<Mutex<ProjectTree>>, String> {
    TREES
        .get(handle)
        .ok_or_else(|| "no such project tree".to_owned())
}

/// The index a token names.
fn index_of(handle: u64) -> Result<std::sync::Arc<Mutex<AssetIndex>>, String> {
    INDEXES
        .get(handle)
        .ok_or_else(|| "no such asset index".to_owned())
}

/// Runs the operations that need no tree or index.
fn dispatch_files(op: u32, input: &mut Reader<'_>, out: &mut Writer) -> Result<bool, String> {
    match op {
        OP_ENTRY_KIND => out.u8(entry_kind_of(Path::new(&input.str()?)) as u8),
        OP_IS_ASSET => out.bool(is_asset_path(Path::new(&input.str()?))),
        OP_IGNORED_DIRECTORY => out.bool(is_ignored_directory(&input.str()?)),
        OP_IGNORED_RELATIVE => out.bool(is_ignored_relative(&input.str()?)),
        OP_CREATE_FOLDER => put_outcome(out, &create_folder(Path::new(&input.str()?)))?,
        OP_CREATE_DOCUMENT => {
            let path = input.str()?;
            let code = input.u8()?;
            let kind = DocumentKind::from_code(code)
                .ok_or_else(|| format!("unknown document kind {code}"))?;
            put_outcome(out, &create_document(Path::new(&path), kind))?;
        }
        OP_REMOVE_ENTRY => put_outcome(out, &remove_entry(Path::new(&input.str()?)))?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on projects and behaviours.
fn dispatch_projects(op: u32, input: &mut Reader<'_>, out: &mut Writer) -> Result<bool, String> {
    match op {
        OP_LOAD_PROJECT => put_project(out, &load_project(Path::new(&input.str()?)))?,
        OP_SAVE_PROJECT => {
            let root = input.str()?;
            let settings = get_project(input)?;
            out.bool(save_project(Path::new(&root), &settings));
        }
        OP_CREATE_PROJECT => {
            let root = input.str()?;
            let engine = input.str()?;
            put_outcome(out, &create_project(Path::new(&root), Path::new(&engine)))?;
        }
        OP_ENSURE_STATE => ensure_state_directory(Path::new(&input.str()?)),
        OP_PROJECT_PATHS => {
            let root = input.str()?;
            let settings = get_project(input)?;
            let root = PathBuf::from(root);
            out.str(&project_binary(&root, &settings).to_string_lossy())?;
            out.str(&project_schema_path(&root, &settings).to_string_lossy())?;
        }
        OP_BUILD_STEPS => {
            let root = input.str()?;
            let settings = get_project(input)?;
            let steps = build_steps(Path::new(&root), &settings);
            out.len(steps.len())?;
            for step in &steps {
                put_step(out, step)?;
            }
        }
        OP_RECIPES => {
            let found = recipes(Path::new(&input.str()?));
            out.len(found.len())?;
            for recipe in &found {
                out.str(&recipe.key)?;
                out.str(&recipe.summary)?;
            }
        }
        OP_BEHAVIOR_SOURCE => {
            let engine = input.str()?;
            let request = get_behavior_request(input)?;
            out.bytes
                .extend_from_slice(behavior_source(Path::new(&engine), &request).as_bytes());
        }
        OP_ADD_BEHAVIOR => {
            let root = input.str()?;
            let engine = input.str()?;
            let request = get_behavior_request(input)?;
            let scaffold = add_behavior(Path::new(&root), Path::new(&engine), &request);
            out.bool(scaffold.ok);
            out.str(&scaffold.message)?;
            out.str(&scaffold.source.to_string_lossy())?;
        }
        OP_BEHAVIOR_NAMES => {
            let name = input.str()?;
            out.str(&class_name(&name))?;
            out.str(&file_stem(&name))?;
            out.str(&type_key(&name))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on a tree.
fn dispatch_tree(
    op: u32,
    handle: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_TREE_SET_ROOT..=OP_TREE_WATCHING).contains(&op) {
        return Ok(false);
    }
    let tree = tree_of(handle)?;
    let mut tree = locked(&tree);
    match op {
        OP_TREE_SET_ROOT => tree.set_root(PathBuf::from(input.str()?)),
        OP_TREE_RESCAN => tree.scan(),
        OP_TREE_CHANGES => put_changes(out, &tree.take_changes())?,
        OP_TREE_LISTING => {
            put_entries(out, tree.files())?;
            put_entries(out, tree.folders())?;
        }
        OP_TREE_WATCHING => out.bool(tree.watching()),
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs the operations on an index.
fn dispatch_index(
    op: u32,
    handle: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_INDEX_SET_ROOT..=OP_INDEX_LISTING).contains(&op) {
        return Ok(false);
    }
    let index = index_of(handle)?;
    let mut index = locked(&index);
    match op {
        OP_INDEX_SET_ROOT => index.set_root(PathBuf::from(input.str()?)),
        OP_INDEX_SCAN => index.scan(),
        OP_INDEX_ADD => {
            let id = input.guid()?;
            let relative = input.str()?;
            index.add(id, relative);
        }
        OP_INDEX_PATH_FOR => out.str(index.path_for(input.guid()?))?,
        OP_INDEX_ID_FOR => out.guid(index.id_for(&input.str()?)),
        OP_INDEX_LISTING => {
            out.len(index.entries().len())?;
            for entry in index.entries() {
                out.guid(entry.id);
                out.str(&entry.relative)?;
            }
            out.len(index.duplicates().len())?;
            for duplicate in index.duplicates() {
                out.str(duplicate)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Runs one operation over its request.
fn dispatch(op: u32, handle: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = Reader::new(request);
    let mut out = Writer::default();
    let known = dispatch_files(op, &mut input, &mut out)?
        || dispatch_projects(op, &mut input, &mut out)?
        || dispatch_tree(op, handle, &mut input, &mut out)?
        || dispatch_index(op, handle, &mut input, &mut out)?;
    if !known {
        return Err(format!("unknown project operation {op}"));
    }
    if !input.finished() {
        return Err("project request has trailing bytes".to_owned());
    }
    Ok(out.bytes)
}

/// Creates an empty project tree and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_project_tree_create() -> u64 {
    TREES.insert(Mutex::new(ProjectTree::new()))
}

/// Drops a project tree, stopping its watch.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_project_tree_close(tree: u64) {
    TREES.remove(tree);
}

/// Creates an empty asset index and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_project_index_create() -> u64 {
    INDEXES.insert(Mutex::new(AssetIndex::new()))
}

/// Drops an asset index.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_project_index_close(index: u64) {
    INDEXES.remove(index);
}

/// Runs a project operation.
///
/// Returns a [`Status`](super::status::Status) as an `int32_t`; see
/// [`call::answer`] for the buffer protocol. `handle` names the tree or index
/// an operation acts on and is ignored by the others.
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
pub unsafe extern "C" fn voxel_project_call(
    op: u32,
    handle: u64,
    input: *const u8,
    length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller's guarantees are exactly those `answer` requires.
    unsafe {
        call::answer("project", input, length, output, message, |request| {
            dispatch(op, handle, request)
        })
    }
}
