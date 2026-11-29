//! The menu bar: File, Edit, Add, View and Project, built from the action
//! table so labels and shortcut text come from one place, and the Play button
//! at its right end.

use voxel_authoring::document::{CreateEntry, create_entries};
use voxel_gui::{
    Interactive, Menu, MenuBar, MenuItem, Styled, button, h_flex, menu, menu_bar, menu_item,
    menu_separator, submenu,
};

use super::actions::{EditorAction, action_label, action_shortcut};
use super::message::Message;
use super::state::EditorState;

/// The item that requests an action, with its label and shortcut text.
pub fn action_item(action: EditorAction, enabled: bool) -> MenuItem<Message> {
    let item = menu_item(action_label(action), Message::action(action)).enabled(enabled);
    match action_shortcut(action) {
        Some(shortcut) => item.shortcut(shortcut),
        None => item,
    }
}

/// The item that creates an entity of a component type through an action.
fn create_item(action: EditorAction, entry: &CreateEntry, enabled: bool) -> MenuItem<Message> {
    menu_item(
        entry.label.clone(),
        Message::action_with(action, entry.component_type.clone()),
    )
    .enabled(enabled)
}

/// The Create items: the bare entity of the action, the types without a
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

/// What the menus enable and disable themselves by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuFacts {
    /// Whether a document is open.
    pub document: bool,
    /// Whether the document has a selection.
    pub selection: bool,
    /// Whether the document can undo.
    pub can_undo: bool,
    /// Whether the document can redo.
    pub can_redo: bool,
    /// Whether nodes are on the clipboard.
    pub can_paste: bool,
    /// Whether a project is open.
    pub project: bool,
    /// Whether any recent project is known.
    pub recent: bool,
}

impl MenuFacts {
    /// The facts of the editor now.
    pub fn of(state: &EditorState) -> Self {
        let context = &state.context;
        let document = context.documents.current();
        Self {
            document: document.is_some(),
            selection: document.is_some_and(|document| !document.selection().is_empty()),
            can_undo: document.is_some_and(|document| document.history().can_undo()),
            can_redo: document.is_some_and(|document| document.history().can_redo()),
            can_paste: document.is_some()
                && !(context.clipboard.entities.is_empty()
                    && context.clipboard.instances.is_empty()),
            project: !context.project_root.as_os_str().is_empty(),
            recent: !context.settings.recent_projects.is_empty(),
        }
    }
}

/// The File menu.
fn file_menu(state: &EditorState, facts: MenuFacts) -> Menu<Message> {
    let recent = state
        .context
        .settings
        .recent_projects
        .iter()
        .map(|root| menu_item(root.clone(), Message::OpenRecentProject(root.clone())))
        .collect();
    menu(
        "File",
        vec![
            action_item(EditorAction::NewScene, true),
            action_item(EditorAction::NewPrefab, true),
            action_item(EditorAction::NewUi, true),
            action_item(EditorAction::OpenDocument, true),
            menu_separator(),
            action_item(EditorAction::SaveDocument, facts.document),
            action_item(EditorAction::SaveDocumentAs, facts.document),
            action_item(EditorAction::CloseDocument, facts.document),
            menu_separator(),
            action_item(EditorAction::NewProject, true),
            action_item(EditorAction::OpenProject, true),
            action_item(EditorAction::BuildProject, facts.project),
            action_item(EditorAction::RefreshSchema, facts.project),
            submenu("Recent Projects", recent).enabled(facts.recent),
            menu_separator(),
            menu_item("Settings...", Message::ShowSettings(true)),
            action_item(EditorAction::Quit, true),
        ],
    )
}

/// The Edit menu.
fn edit_menu(facts: MenuFacts) -> Menu<Message> {
    menu(
        "Edit",
        vec![
            action_item(EditorAction::Undo, facts.can_undo),
            action_item(EditorAction::Redo, facts.can_redo),
            menu_separator(),
            action_item(EditorAction::CopySelection, facts.selection),
            action_item(EditorAction::CutSelection, facts.selection),
            action_item(EditorAction::PasteNodes, facts.can_paste),
            menu_separator(),
            action_item(EditorAction::DuplicateSelection, facts.selection),
            action_item(EditorAction::RenameSelection, facts.selection),
            action_item(EditorAction::DeleteSelection, facts.selection),
            menu_separator(),
            action_item(EditorAction::SaveSelectionAsPrefab, facts.selection),
        ],
    )
}

/// The Add menu: Create, then the items that need a selection.
fn add_menu(state: &EditorState, facts: MenuFacts) -> Menu<Message> {
    let entries = create_entries(state.context.registry.schema_set());
    let mut items = create_items(&entries, EditorAction::AddEntity, facts.document);
    items.push(menu_separator());
    items.push(action_item(EditorAction::AddChildEntity, facts.selection));
    items.push(action_item(
        EditorAction::CreateEmptyParent,
        facts.selection,
    ));
    menu("Add", items)
}

/// The View menu: a toggle per panel, the camera items and Reset Layout.
fn view_menu(state: &EditorState, facts: MenuFacts) -> Menu<Message> {
    let mut items: Vec<MenuItem<Message>> = state
        .panels
        .listed()
        .map(|entry| {
            let shown = state.dock.is_visible(&entry.id.into());
            menu_item(
                entry.title,
                Message::SetPanelVisible {
                    panel: entry.id,
                    visible: !shown,
                },
            )
            .checked(shown)
        })
        .collect();
    items.push(menu_separator());
    items.push(action_item(EditorAction::FocusSelection, facts.document));
    items.push(action_item(EditorAction::FocusOrigin, facts.document));
    items.push(action_item(EditorAction::ResetLayout, true));
    menu("View", items)
}

/// The words on the schema line of the Project menu.
pub fn schema_line(state: &EditorState) -> String {
    match (&state.context.schema, state.context.schema_stale) {
        (Some(schema), true) => format!("Schema {} (stale)", schema.build_id),
        (Some(schema), false) => format!("Schema {}", schema.build_id),
        (None, _) => "No game schema".to_owned(),
    }
}

/// The Project menu: the project, play and build, and attached sessions.
fn project_menu(state: &EditorState, facts: MenuFacts) -> Menu<Message> {
    let context = &state.context;
    let running = context.launcher.running();
    let mut items = vec![
        menu_item(context.project.name.clone(), Message::Noop).disabled(),
        menu_item(schema_line(state), Message::Noop).disabled(),
        menu_separator(),
        menu_item("Project Settings...", Message::ShowProjectSettings(true)).enabled(facts.project),
        menu_separator(),
        action_item(EditorAction::PlayGame, facts.document && !running),
        action_item(EditorAction::BuildAndPlay, facts.document && !running),
        action_item(EditorAction::StopGame, running),
        action_item(EditorAction::PublishProject, facts.project),
        menu_separator(),
        menu_item(
            "Allow attached sessions",
            Message::SetAllowAttach(!context.settings.allow_attach),
        )
        .checked(context.settings.allow_attach),
    ];
    if context.session.listening() {
        items.push(
            menu_item(
                format!(
                    "Session {} on 127.0.0.1:{}",
                    context.session.name(),
                    context.session.port()
                ),
                Message::Noop,
            )
            .disabled(),
        );
    }
    menu("Project", items)
}

/// The menus of the bar, in order.
pub fn menus(state: &EditorState) -> Vec<Menu<Message>> {
    let facts = MenuFacts::of(state);
    vec![
        file_menu(state, facts),
        edit_menu(facts),
        add_menu(state, facts),
        view_menu(state, facts),
        project_menu(state, facts),
    ]
}

/// The menu bar with the Play or Stop button at its right end.
pub fn menu_bar_view(state: &EditorState) -> MenuBar<Message> {
    let running = state.context.launcher.running();
    let play = if running {
        button::<Message>(super::actions::action_label(EditorAction::StopGame))
            .on_click(Message::action(EditorAction::StopGame))
    } else {
        button::<Message>(super::actions::action_label(EditorAction::PlayGame))
            .primary()
            .on_click(Message::action(EditorAction::PlayGame))
    };
    menu_bar(menus(state), state.shell.menu.clone(), Message::Noop)
        .trailing(h_flex::<Message>().px(4.0).child(play))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The labels of a menu's items, separators skipped.
    fn labels(menu: &Menu<Message>) -> Vec<String> {
        menu.items
            .iter()
            .filter_map(|item| item.label().map(str::to_owned))
            .collect()
    }

    /// A menu is found by its words.
    fn find<'a>(menus: &'a [Menu<Message>], name: &str) -> &'a Menu<Message> {
        menus
            .iter()
            .find(|menu| menu.label == name)
            .expect("menu present")
    }

    /// The bar has the five menus of the editor in order.
    #[test]
    fn the_bar_lists_every_menu() {
        let state = crate::app::tests::editor_state();
        let all = menus(&state);
        let names: Vec<&str> = all.iter().map(|menu| menu.label.as_str()).collect();
        assert_eq!(names, ["File", "Edit", "Add", "View", "Project"]);
    }

    /// The File menu carries every document and project action from the table.
    #[test]
    fn file_menu_lists_the_actions() {
        let state = crate::app::tests::editor_state();
        let all = menus(&state);
        let names = labels(find(&all, "File"));
        for action in [
            EditorAction::NewScene,
            EditorAction::OpenDocument,
            EditorAction::SaveDocumentAs,
            EditorAction::OpenProject,
            EditorAction::BuildProject,
            EditorAction::Quit,
        ] {
            assert!(
                names.contains(&action_label(action).to_owned()),
                "{action:?}"
            );
        }
        assert!(names.contains(&"Recent Projects".to_owned()));
    }

    /// Edit items follow the selection: nothing selected disables them.
    #[test]
    fn edit_items_follow_the_facts() {
        let none = edit_menu(MenuFacts::default());
        let enabled = |menu: &Menu<Message>, label: &str| {
            menu.items.iter().any(|item| {
                matches!(item, MenuItem::Action(action) if action.label == label && action.enabled)
            })
        };
        assert!(!enabled(&none, "Copy"));
        let some = edit_menu(MenuFacts {
            selection: true,
            can_undo: true,
            ..MenuFacts::default()
        });
        assert!(enabled(&some, "Copy"));
        assert!(enabled(&some, "Undo"));
        assert!(!enabled(&some, "Redo"));
    }

    /// Shortcut text comes from the action table.
    #[test]
    fn shortcuts_come_from_the_table() {
        let item = action_item(EditorAction::SaveDocument, true);
        match item {
            MenuItem::Action(action) => assert_eq!(action.shortcut.as_deref(), Some("Ctrl+S")),
            _ => panic!("an action item"),
        }
    }

    /// The View menu has a checked toggle per panel and the Project menu the
    /// attach toggle.
    #[test]
    fn view_and_project_toggles() {
        let state = crate::app::tests::editor_state();
        let all = menus(&state);
        let view = find(&all, "View");
        let toggles = view
            .items
            .iter()
            .filter(|item| matches!(item, MenuItem::Action(action) if action.checked.is_some()))
            .count();
        assert_eq!(toggles, state.panels.listed().count());
        let project = find(&all, "Project");
        assert!(labels(project).contains(&"Allow attached sessions".to_owned()));
    }

    /// Panels that are never listed stay out of the View menu, and the
    /// animation panel is offered unchecked until it is opened.
    #[test]
    fn view_menu_skips_unlisted_panels() {
        let state = crate::app::tests::editor_state();
        assert!(state.panels.entries().iter().any(|entry| !entry.listed));
        let all = menus(&state);
        let view = labels(find(&all, "View"));
        for entry in state.panels.entries() {
            assert_eq!(
                view.contains(&entry.title.to_owned()),
                entry.listed,
                "{}",
                entry.id
            );
        }
        assert!(view.contains(&"Animation".to_owned()));
        assert!(!state.dock.is_visible(&"animation".into()));
    }

    /// The Add menu offers a Create item per registered component category.
    #[test]
    fn add_menu_lists_component_types() {
        let state = crate::app::tests::editor_state();
        let all = menus(&state);
        let add = labels(find(&all, "Add"));
        assert!(add.contains(&action_label(EditorAction::AddEntity).to_owned()));
        assert!(add.len() > 4);
    }
}
