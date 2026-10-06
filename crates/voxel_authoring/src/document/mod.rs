//! Documents: the open scene, prefab or interface with its history and
//! selection, the commands that edit it, loading and saving, and the editing
//! rules over components, prefab overrides and nodes.
//!
//! Modules:
//!
//! - `kind`: document kinds, change kinds and the address of a component
//! - `state`: the undoable content of a document
//! - `command`: the undoable edits
//! - `history`: the undo and redo stack
//! - `selection`: the selected nodes
//! - `document`: the open document
//! - `list`: the open documents of an editor
//! - `io`: loading, parsing and saving
//! - `nodes`: queries and structural edits over document nodes
//! - `components`: component creation and the requirement rules
//! - `edit`: the editing rules that run commands on a document

pub mod command;
pub mod components;
#[allow(
    clippy::module_inception,
    reason = "the module holds the Document type"
)]
pub mod document;
pub mod edit;
pub mod history;
pub mod io;
pub mod kind;
pub mod list;
pub mod nodes;
pub mod selection;
pub mod state;

pub use command::{
    Command, ReplaceStateCommand, SetEntityCommand, SetInstanceCommand, SetSettingsCommand,
};
pub use components::{
    can_add_component, component_dependents, find_component_by_id, is_ui_component, make_component,
    make_entity, missing_requirements,
};
pub use document::Document;
pub use edit::component_edit::{
    ComponentEdit, added_component, move_component, paste_component_values, removed_component,
    reset_component, set_component_enabled,
};
pub use edit::create::{
    CreateEntry, EntityRequest, create_entity, create_entries, creation_parent, instantiate_asset,
    interface_parent, prefab_instance, vox_entity,
};
pub use edit::overrides::{
    OverrideDiagnostic, clear_instance_override, clear_instance_overrides, extracted_prefab,
    merge_overrides, orphaned_overrides, set_instance_override, unpack_instance,
};
pub use edit::reload::{Reload, ReloadOutcome, changed_on_disk, reload_document};
pub use edit::structure::{
    create_empty_parent, insert_nodes, move_nodes, remove_nodes, rename_node, set_nodes_active,
};
pub use edit::transform::{commit_node_transform, preview_node_transform};
pub use history::{History, HistoryStep};
pub use io::{load_document, read_document_text, save_document_file};
pub use kind::{
    ComponentTarget, DocumentChange, DocumentKind, document_extension, document_kind_of,
    document_label,
};
pub use list::DocumentList;
pub use nodes::{NodeKind, NodeRef};
pub use selection::Selection;
pub use state::DocumentState;
