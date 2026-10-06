//! The context menus of the hierarchy: the items that act on the selection and
//! the Create items, one per registered component type.

use voxel_authoring::document::CreateEntry;
use voxel_gui::{MenuItem, menu_item, menu_separator, submenu};

use crate::app::actions::{EditorAction, action_label, action_shortcut};
use crate::app::message::Message;

/// The item that requests an action, with its label and shortcut.
pub fn action_item(action: EditorAction, enabled: bool) -> MenuItem<Message> {
    let item = menu_item(action_label(action), Message::action(action)).enabled(enabled);
    match action_shortcut(action) {
        Some(shortcut) => item.shortcut(shortcut),
        None => item,
    }
}

/// The items that act on the selection and the clipboard.
pub fn edit_items(has_selection: bool, can_paste: bool) -> Vec<MenuItem<Message>> {
    vec![
        action_item(EditorAction::CutSelection, has_selection),
        action_item(EditorAction::CopySelection, has_selection),
        action_item(EditorAction::PasteNodes, can_paste),
        submenu(
            "Paste Special",
            vec![action_item(EditorAction::PasteAsChild, true)],
        )
        .enabled(can_paste),
        menu_separator(),
        action_item(EditorAction::RenameSelection, has_selection),
        action_item(EditorAction::DuplicateSelection, has_selection),
        action_item(EditorAction::DeleteSelection, has_selection),
        menu_separator(),
        action_item(EditorAction::SelectChildren, has_selection),
        action_item(EditorAction::CreateEmptyParent, has_selection),
        action_item(EditorAction::SetAsFirstSibling, has_selection),
        action_item(EditorAction::SetAsLastSibling, has_selection),
        menu_separator(),
        action_item(EditorAction::FocusSelection, has_selection),
        action_item(EditorAction::SaveSelectionAsPrefab, has_selection),
    ]
}

/// The item that creates an entity with a component type through an action.
fn create_item(action: EditorAction, entry: &CreateEntry, enabled: bool) -> MenuItem<Message> {
    menu_item(
        entry.label.clone(),
        Message::action_with(action, entry.component_type.clone()),
    )
    .enabled(enabled)
}

/// The Create items: the bare entity of the action, then the types without a
/// category, then a submenu per category in the order the categories appear.
pub fn create_items(
    entries: &[CreateEntry],
    action: EditorAction,
    enabled: bool,
) -> Vec<MenuItem<Message>> {
    let mut items = vec![action_item(action, enabled), menu_separator()];
    items.extend(
        entries
            .iter()
            .filter(|entry| entry.category.is_empty())
            .map(|entry| create_item(action, entry, enabled)),
    );
    let mut categories: Vec<&str> = Vec::new();
    for entry in entries {
        if !entry.category.is_empty() && !categories.contains(&entry.category.as_str()) {
            categories.push(&entry.category);
        }
    }
    for category in categories {
        let members = entries
            .iter()
            .filter(|entry| entry.category == category)
            .map(|entry| create_item(action, entry, enabled))
            .collect();
        items.push(submenu(category, members).enabled(enabled));
    }
    items
}

/// The menu of a node: the edit items, then Create under it as children.
pub fn node_menu(
    entries: &[CreateEntry],
    has_selection: bool,
    can_paste: bool,
) -> Vec<MenuItem<Message>> {
    let mut items = edit_items(has_selection, can_paste);
    items.push(menu_separator());
    items.extend(create_items(entries, EditorAction::AddChildEntity, true));
    items
}

/// The menu of the root row and of the empty list: Create, then Paste.
pub fn root_menu(entries: &[CreateEntry], can_paste: bool) -> Vec<MenuItem<Message>> {
    let mut items = create_items(entries, EditorAction::AddEntity, true);
    items.push(menu_separator());
    items.push(action_item(EditorAction::PasteNodes, can_paste));
    items
}

/// The menu of the Create button.
pub fn toolbar_menu(entries: &[CreateEntry]) -> Vec<MenuItem<Message>> {
    create_items(entries, EditorAction::AddEntity, true)
}
