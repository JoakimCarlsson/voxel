//! What the hierarchy panel keeps between frames.

use std::cell::{Cell, RefCell};

use voxel_document::Guid;
use voxel_gui::{
    ExpandState, FieldHandle, MenuHandle, ScrollHandle, field_state, menu_state, scroll_state,
};

/// What a context menu of the hierarchy was opened on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuTarget {
    /// A node.
    Node(Guid),
    /// The document root row.
    Root,
    /// The empty part of the list.
    #[default]
    Background,
    /// The Create button.
    Toolbar,
}

/// The state of the hierarchy panel.
pub struct HierarchyState {
    /// The nodes that are closed; every other node is open.
    pub collapsed: RefCell<ExpandState<Guid>>,
    /// The project revision whose saved state is loaded.
    pub project_revision: Cell<u64>,
    /// The document path whose saved state is loaded.
    pub document_path: RefCell<String>,
    /// The scroll position of the list.
    pub scroll: ScrollHandle,
    /// The filter text.
    pub filter: FieldHandle,
    /// The name being typed in a rename.
    pub name: FieldHandle,
    /// The node whose name the rename field was last filled with.
    pub name_for: Cell<Guid>,
    /// The primary node the list was last scrolled to.
    pub revealed: Cell<Guid>,
    /// The open state of the context menu.
    pub menu: MenuHandle,
    /// The open state of the Create button's menu.
    pub toolbar_menu: MenuHandle,
    /// What the context menu is on.
    pub menu_target: Cell<MenuTarget>,
}

impl HierarchyState {
    /// A panel with every node open, no filter and no rename.
    pub fn new() -> Self {
        Self {
            collapsed: RefCell::new(ExpandState::new()),
            project_revision: Cell::new(u64::MAX),
            document_path: RefCell::new(String::new()),
            scroll: scroll_state(),
            filter: field_state("", false),
            name: field_state("", false),
            name_for: Cell::new(Guid::NONE),
            revealed: Cell::new(Guid::NONE),
            menu: menu_state(),
            toolbar_menu: menu_state(),
            menu_target: Cell::new(MenuTarget::Background),
        }
    }

    /// The filter text.
    pub fn query(&self) -> String {
        self.filter.borrow().edit.text().to_owned()
    }
}

impl Default for HierarchyState {
    /// A panel with every node open, no filter and no rename.
    fn default() -> Self {
        Self::new()
    }
}
