//! The hierarchy panel: the nodes of the current document as a tree with
//! selection, drag and drop, inline rename, filtering and context menus.

use std::cell::Cell;

use voxel_authoring::document::nodes::{node_active, node_order};
use voxel_authoring::document::{NodeKind, NodeRef, move_nodes, set_nodes_active};
use voxel_authoring::document::{instantiate_asset, rename_node};
use voxel_document::{EntityDocument, Guid};
use voxel_gui::{
    Element, FocusId, Ghost, Interactive, Modifiers, ModifiersExt, RowZone, RowZones, Styled, Tone,
    TreeKey, button, context_menu, div, field, h_flex, icon, icon_button, icons, reveal_row,
    row_list, tree_row, tree_row_height, v_flex,
};

use super::hierarchy_logic::{
    Badge, KeyCommand, drag_nodes, drop_destination, inherited_active, key_command, move_selection,
    node_badge, open_subtree, reveal_ancestors, row_label, select_range, selectable_ids,
    visible_model,
};
use super::hierarchy_menu::{node_menu, root_menu, toolbar_menu};
use super::hierarchy_state::{HierarchyState, MenuTarget};
use super::payload::Dragged;
use super::registry::View;
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;

thread_local! {
    /// The state of the panel.
    static PANEL: HierarchyState = HierarchyState::new();
    /// The rename request of the editor that was last acted on.
    static HANDLED_REQUEST: Cell<Option<Guid>> = const { Cell::new(None) };
    /// The node being renamed.
    static RENAMING: Cell<Guid> = const { Cell::new(Guid::NONE) };
}

/// The name of the keyboard focus of the list.
const LIST_FOCUS: FocusId = FocusId::named("hierarchy.list");
/// The name of the keyboard focus of the filter field.
const FILTER_FOCUS: FocusId = FocusId::named("hierarchy.filter");
/// The name of the keyboard focus of the rename field.
const RENAME_FOCUS: FocusId = FocusId::named("hierarchy.rename");
/// The rows a page key moves.
const PAGE: isize = 10;

/// A message of the hierarchy.
#[derive(Clone)]
pub enum Message {
    /// A row was clicked with these modifiers held.
    Click {
        /// The node.
        node: Guid,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// The arrow of a row asked for an open state.
    Toggle {
        /// The node; unset for the document root.
        node: Guid,
        /// Whether it is to be open.
        open: bool,
        /// Whether Alt was held, which applies it to the whole subtree.
        subtree: bool,
    },
    /// A key was pressed in the list.
    Key(KeyCommand),
    /// Start renaming a node.
    BeginRename(Guid),
    /// The rename was confirmed with this name.
    CommitRename(String),
    /// The rename was cancelled.
    CancelRename,
    /// The eye of a row was clicked.
    ToggleActive(Guid),
    /// Something was dropped on a row.
    Drop {
        /// What was dragged.
        dragged: Dragged,
        /// The row dropped on; unset for the document root.
        target: Guid,
        /// Where on the row.
        zone: RowZone,
        /// Whether the row is an open node with children.
        open_branch: bool,
    },
    /// A context menu opened on something.
    MenuOn(MenuTarget),
    /// The context menu closed.
    MenuClosed,
    /// Open or close every node.
    SetAllOpen(bool),
    /// The empty part of the list was clicked.
    ClearSelection,
}

/// Wraps a hierarchy message as an application message.
fn wrap(message: Message) -> AppMessage {
    AppMessage::Panel(super::Message::Hierarchy(message))
}

/// The saved path of the current document, if it has one.
fn document_path(state: &EditorState) -> Option<String> {
    let document = state.context.documents.current()?;
    let relative = document
        .path()
        .strip_prefix(state.context.assets.root())
        .ok()?;
    Some(crate::app::settings::generic_text(relative))
}

/// Loads the current document's closed nodes when the project or tab changes.
fn sync_expansion(state: &EditorState) {
    let path = document_path(state).unwrap_or_default();
    with_panel(|panel| {
        if panel.project_revision.get() == state.context.project_revision
            && *panel.document_path.borrow() == path
        {
            return;
        }
        panel.project_revision.set(state.context.project_revision);
        *panel.document_path.borrow_mut() = path.clone();
        let mut collapsed = panel.collapsed.borrow_mut();
        collapsed.collapse_all();
        if let Some(ids) = state.context.project_state.hierarchy_closed.get(&path) {
            for id in ids {
                collapsed.set(id, true);
            }
        }
        panel.revealed.set(Guid::NONE);
    });
}

/// Saves the current document's closed nodes in per-project editor state.
fn save_expansion(state: &mut EditorState) {
    let Some(path) = document_path(state) else {
        return;
    };
    let Some(document) = state.context.documents.current() else {
        return;
    };
    let closed = with_panel(|panel| {
        let collapsed = panel.collapsed.borrow();
        std::iter::once(Guid::NONE)
            .chain(
                node_order(document.content())
                    .into_iter()
                    .map(|node| node.id),
            )
            .filter(|id| collapsed.is_expanded(id))
            .collect::<Vec<_>>()
    });
    if closed.is_empty() {
        state.context.project_state.hierarchy_closed.remove(&path);
    } else {
        state
            .context
            .project_state
            .hierarchy_closed
            .insert(path, closed);
    }
}

/// Runs a function on the state of the panel.
fn with_panel<T>(action: impl FnOnce(&HierarchyState) -> T) -> T {
    PANEL.with(action)
}

/// The rows of the current document in the order they are listed, for the
/// filter typed.
fn current_rows(state: &EditorState) -> Vec<Guid> {
    let Some(document) = state.context.documents.current() else {
        return Vec::new();
    };
    with_panel(|panel| {
        let query = panel.query();
        let collapsed = panel.collapsed.borrow();
        let model = visible_model(
            &state.context.registry,
            document.content(),
            &collapsed,
            &query,
        );
        selectable_ids(&model)
    })
}

/// Fills the rename field with a node's name and selects it all.
fn begin_rename(state: &mut EditorState, node: Guid) {
    let Some(document) = state.context.documents.current_mut() else {
        return;
    };
    if !document.content().has_node(node) {
        return;
    }
    let name = voxel_authoring::document::nodes::node_name(document.content(), node).to_owned();
    document.selection_mut().set(node);
    with_panel(|panel| {
        reveal_ancestors(&mut panel.collapsed.borrow_mut(), document.content(), node);
        let mut field = panel.name.borrow_mut();
        field.edit.set_text(&name);
        field.edit.select_all();
        panel.name_for.set(node);
    });
    RENAMING.with(|renaming| renaming.set(node));
}

/// Ends the rename and forgets the editor's request.
fn end_rename(state: &mut EditorState) {
    RENAMING.with(|renaming| renaming.set(Guid::NONE));
    HANDLED_REQUEST.with(|handled| handled.set(None));
    state.rename_request = None;
}

/// Applies a click to the selection: shift selects a range, control toggles,
/// otherwise the row alone is selected.
fn apply_click(state: &mut EditorState, node: Guid, modifiers: Modifiers) {
    let rows = current_rows(state);
    let Some(document) = state.context.documents.current_mut() else {
        return;
    };
    if modifiers.shift() {
        let anchor = document.selection().primary();
        select_range(document.selection_mut(), &rows, anchor, node);
    } else if modifiers.command() {
        document.selection_mut().toggle(node);
    } else {
        document.selection_mut().set(node);
    }
}

/// Moves the selection to the first or last row, or a page away.
fn apply_tree_key(state: &mut EditorState, key: TreeKey) {
    let rows = current_rows(state);
    let Some(document) = state.context.documents.current_mut() else {
        return;
    };
    let primary = document.selection().primary();
    let has_node = document.content().has_node(primary);
    match key {
        TreeKey::Right if has_node => with_panel(|panel| {
            panel.collapsed.borrow_mut().set(&primary, false);
        }),
        TreeKey::Left if has_node => with_panel(|panel| {
            panel.collapsed.borrow_mut().set(&primary, true);
        }),
        TreeKey::Home => move_selection(
            document.selection_mut(),
            &rows,
            -(rows.len() as isize),
            false,
        ),
        TreeKey::End => move_selection(document.selection_mut(), &rows, rows.len() as isize, false),
        TreeKey::PageUp => move_selection(document.selection_mut(), &rows, -PAGE, false),
        TreeKey::PageDown => move_selection(document.selection_mut(), &rows, PAGE, false),
        _ => {}
    }
}

/// Applies a key command.
fn apply_key(state: &mut EditorState, command: KeyCommand) {
    match command {
        KeyCommand::Step { delta, extend } => {
            let rows = current_rows(state);
            if let Some(document) = state.context.documents.current_mut() {
                move_selection(document.selection_mut(), &rows, delta, extend);
            }
        }
        KeyCommand::Tree(key) => apply_tree_key(state, key),
        KeyCommand::Rename => {
            let primary = state
                .context
                .documents
                .current()
                .map(|document| document.selection().primary());
            if let Some(node) = primary.filter(|node| node.valid()) {
                begin_rename(state, node);
            }
        }
        KeyCommand::Delete => state.context.delete_selection("Delete"),
        KeyCommand::ToggleActive => state.context.toggle_active(),
        KeyCommand::ClearSelection => {
            if !state.context.launcher.running()
                && let Some(document) = state.context.documents.current_mut()
            {
                document.selection_mut().clear();
            }
        }
    }
}

/// Applies a drop of nodes or an asset.
fn apply_drop(state: &mut EditorState, dragged: &Dragged, parent: Guid, index: usize) {
    let context = &mut state.context;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    match dragged {
        Dragged::Nodes(nodes) => move_nodes(document, nodes, parent, index),
        Dragged::Asset(relative) => {
            match instantiate_asset(
                document,
                context.registry.schema_set(),
                context.assets.index(),
                relative,
                parent,
            ) {
                Ok(added) => move_nodes(document, &[added], parent, index),
                Err(problem) => context.console.error(problem),
            }
        }
    }
}

/// Applies a hierarchy message.
pub fn update(state: &mut EditorState, message: Message) {
    sync_expansion(state);
    match message {
        Message::Click { node, modifiers } => {
            if RENAMING.with(Cell::get) != node {
                end_rename(state);
            }
            apply_click(state, node, modifiers);
        }
        Message::Toggle {
            node,
            open,
            subtree,
        } => {
            let Some(document) = state.context.documents.current() else {
                return;
            };
            with_panel(|panel| {
                let mut collapsed = panel.collapsed.borrow_mut();
                if subtree {
                    open_subtree(&mut collapsed, document.content(), node, open);
                } else {
                    collapsed.set(&node, !open);
                }
            });
        }
        Message::Key(command) => apply_key(state, command),
        Message::BeginRename(node) => begin_rename(state, node),
        Message::CommitRename(name) => {
            let node = RENAMING.with(Cell::get);
            end_rename(state);
            if let Some(document) = state.context.documents.current_mut() {
                rename_node(document, node, &name);
            }
        }
        Message::CancelRename => end_rename(state),
        Message::ToggleActive(node) => {
            if let Some(document) = state.context.documents.current_mut()
                && document.content().has_node(node)
            {
                let active = node_active(document.content(), node);
                set_nodes_active(document, &[node], !active);
            }
        }
        Message::Drop {
            dragged,
            target,
            zone,
            open_branch,
        } => {
            let Some(document) = state.context.documents.current() else {
                return;
            };
            let (parent, index) = drop_destination(document.content(), target, zone, open_branch);
            apply_drop(state, &dragged, parent, index);
        }
        Message::MenuOn(target) => {
            with_panel(|panel| panel.menu_target.set(target));
            if let (MenuTarget::Node(node), Some(document)) =
                (target, state.context.documents.current_mut())
                && !document.selection().contains(node)
            {
                document.selection_mut().set(node);
            }
        }
        Message::MenuClosed => with_panel(|panel| panel.menu.borrow_mut().close()),
        Message::SetAllOpen(open) => {
            let Some(document) = state.context.documents.current() else {
                return;
            };
            with_panel(|panel| {
                open_subtree(
                    &mut panel.collapsed.borrow_mut(),
                    document.content(),
                    Guid::NONE,
                    open,
                );
                panel.collapsed.borrow_mut().set(&Guid::NONE, false);
            });
        }
        Message::ClearSelection => {
            end_rename(state);
            if let Some(document) = state.context.documents.current_mut() {
                document.selection_mut().clear();
            }
        }
    }
    save_expansion(state);
}

/// Everything one visible row needs, as plain data the row builder can own.
#[derive(Clone)]
struct RowSpec {
    /// The node; unset for the document root.
    node: Guid,
    /// How many ancestors the row has.
    depth: usize,
    /// The words.
    label: String,
    /// The icon.
    badge: Badge,
    /// Whether the row has children, and whether they are shown.
    branch: Option<bool>,
    /// Whether the node is selected.
    selected: bool,
    /// Whether the keyboard cursor is on the node.
    cursor: bool,
    /// Whether the node itself is active.
    active: bool,
    /// Whether the node and its ancestors are active.
    inherited: bool,
    /// What a drag of the row carries; empty for the root.
    carried: Vec<Guid>,
    /// Whether the rows take drops in the gaps around them.
    droppable: bool,
}

/// The tone of a row's label.
fn label_tone(spec: &RowSpec) -> Tone {
    if !spec.inherited {
        Tone::Disabled
    } else if spec.badge.tone == Tone::Accent {
        Tone::Accent
    } else {
        Tone::Primary
    }
}

/// The eye at the right edge of a row.
fn eye(node: Guid, active: bool) -> impl Element<AppMessage> + use<> {
    div()
        .px(2.0)
        .on_click(wrap(Message::ToggleActive(node)))
        .tooltip(if active { "Hide" } else { "Show" })
        .child(
            icon(if active { icons::EYE } else { icons::EYE_OFF }).tone(if active {
                Tone::Secondary
            } else {
                Tone::Disabled
            }),
        )
}

/// Builds the element of one row.
fn build_row(spec: &RowSpec, theme: &voxel_gui::Theme) -> Box<dyn Element<AppMessage>> {
    let node = spec.node;
    let mut row = tree_row::<AppMessage>(spec.depth, spec.label.clone())
        .selected(spec.selected)
        .cursor(spec.cursor)
        .tone(label_tone(spec))
        .icon(spec.badge.glyph)
        .icon_color(spec.badge.tone.color(theme));
    if let Some(open) = spec.branch {
        row = row.branch(open).on_toggle(move |open, modifiers| {
            wrap(Message::Toggle {
                node,
                open,
                subtree: modifiers.alt(),
            })
        });
    }
    if !node.valid() {
        row = row
            .icon_color(theme.palette.text_secondary)
            .on_drop::<Dragged>(
                RowZones::INSIDE,
                |_| true,
                move |dragged, zone| {
                    wrap(Message::Drop {
                        dragged: dragged.clone(),
                        target: Guid::NONE,
                        zone,
                        open_branch: false,
                    })
                },
            )
            .on_secondary_click_with(move |event| {
                with_panel(|panel| panel.menu.borrow_mut().open_at(event.position));
                wrap(Message::MenuOn(MenuTarget::Root))
            });
        return Box::new(row);
    }
    let open_branch = spec.branch == Some(true);
    let renaming = RENAMING.with(Cell::get) == node;
    if renaming {
        let (state, name) = with_panel(|panel| (panel.name.clone(), panel.name_for.get()));
        let _ = name;
        row = row.rename(
            RENAME_FOCUS,
            state,
            |text| wrap(Message::CommitRename(text.to_owned())),
            || wrap(Message::CancelRename),
        );
    } else {
        row = row
            .on_click_with(move |event| {
                wrap(Message::Click {
                    node,
                    modifiers: event.modifiers,
                })
            })
            .on_double_click(wrap(Message::BeginRename(node)))
            .on_secondary_click_with(move |event| {
                with_panel(|panel| panel.menu.borrow_mut().open_at(event.position));
                wrap(Message::MenuOn(MenuTarget::Node(node)))
            })
            .badge(eye(node, spec.active));
        let carried = spec.carried.clone();
        let ghost = if carried.len() > 1 {
            Ghost::label(format!("{} nodes", carried.len()))
        } else {
            Ghost::label(spec.label.clone()).with_icon(spec.badge.glyph)
        };
        row = row.drag_source(Dragged::Nodes(carried), ghost);
    }
    if spec.droppable && !renaming {
        row = row.on_drop::<Dragged>(
            RowZones::ALL,
            |_| true,
            move |dragged, zone| {
                wrap(Message::Drop {
                    dragged: dragged.clone(),
                    target: node,
                    zone,
                    open_branch,
                })
            },
        );
    }
    Box::new(row)
}

/// The specs of the visible rows of a document.
fn row_specs(state: &EditorState, document: &voxel_authoring::document::Document) -> Vec<RowSpec> {
    let content: &EntityDocument = document.content();
    let selection = document.selection();
    let registry = &state.context.registry;
    with_panel(|panel| {
        let query = panel.query();
        let filtered = !query.is_empty();
        let model = visible_model(registry, content, &panel.collapsed.borrow(), &query);
        model
            .items()
            .iter()
            .map(|item| {
                let node = item.key;
                if !node.valid() {
                    return RowSpec {
                        node,
                        depth: 0,
                        label: document.tab_label(),
                        badge: Badge {
                            glyph: icons::SCENE,
                            tone: Tone::Secondary,
                        },
                        branch: Some(item.expanded),
                        selected: false,
                        cursor: false,
                        active: true,
                        inherited: true,
                        carried: Vec::new(),
                        droppable: false,
                    };
                }
                let kind = if content.find_instance(node).is_some() {
                    NodeKind::Instance
                } else {
                    NodeKind::Entity
                };
                RowSpec {
                    node,
                    depth: item.depth,
                    label: row_label(content, node),
                    badge: if kind == NodeKind::Entity
                        && content
                            .find_entity(node)
                            .is_some_and(|entity| entity.components.is_empty())
                    {
                        Badge {
                            glyph: if item.expanded {
                                icons::FOLDER_OPEN
                            } else {
                                icons::FOLDER
                            },
                            tone: Tone::Secondary,
                        }
                    } else {
                        node_badge(registry, content, NodeRef { kind, id: node })
                    },
                    branch: item.has_children.then_some(item.expanded),
                    selected: selection.contains(node),
                    cursor: selection.primary() == node,
                    active: node_active(content, node),
                    inherited: inherited_active(content, node),
                    carried: drag_nodes(selection, node),
                    droppable: !filtered,
                }
            })
            .collect()
    })
}

/// The Create button and the filter field.
fn toolbar(state: &EditorState) -> impl Element<AppMessage> + use<> {
    let entries = voxel_authoring::document::create_entries(state.context.registry.schema_set());
    let create = with_panel(|panel| {
        let menu = panel.toolbar_menu.clone();
        let opener = menu.clone();
        context_menu(
            menu,
            button::<AppMessage>("Create")
                .icon(icons::PLUS)
                .on_click_with(move |event| {
                    opener.borrow_mut().open_at(event.position);
                    wrap(Message::MenuOn(MenuTarget::Toolbar))
                }),
            toolbar_menu(&entries),
            wrap(Message::MenuClosed),
        )
    });
    let filter = with_panel(|panel| {
        field::<AppMessage>(FILTER_FOCUS, panel.filter.clone()).placeholder("Filter, or t:Light")
    });
    h_flex()
        .items_center()
        .gap(4.0)
        .p(4.0)
        .child(create)
        .child(div().grow().child(filter))
        .child(
            icon_button::<AppMessage>(icons::DOWN)
                .tooltip("Expand all")
                .on_click(wrap(Message::SetAllOpen(true))),
        )
        .child(
            icon_button::<AppMessage>(icons::UP)
                .tooltip("Collapse all")
                .on_click(wrap(Message::SetAllOpen(false))),
        )
}

/// Takes the editor's request to rename a node when it has not been acted on.
fn pick_up_rename_request(state: &EditorState) {
    let wanted = state.rename_request;
    let handled = HANDLED_REQUEST.with(Cell::get);
    if wanted == handled {
        return;
    }
    HANDLED_REQUEST.with(|cell| cell.set(wanted));
    let (Some(node), Some(document)) = (wanted, state.context.documents.current()) else {
        return;
    };
    if !document.content().has_node(node) {
        return;
    }
    let name = voxel_authoring::document::nodes::node_name(document.content(), node).to_owned();
    with_panel(|panel| {
        reveal_ancestors(&mut panel.collapsed.borrow_mut(), document.content(), node);
        let mut field = panel.name.borrow_mut();
        field.edit.set_text(&name);
        field.edit.select_all();
        panel.name_for.set(node);
    });
    RENAMING.with(|renaming| renaming.set(node));
}

/// Scrolls to the primary node when it changed.
fn reveal_primary(
    document: &voxel_authoring::document::Document,
    specs: &[RowSpec],
    row_height: f32,
) {
    let primary = document.selection().primary();
    with_panel(|panel| {
        if panel.revealed.get() == primary {
            return;
        }
        panel.revealed.set(primary);
        if let Some(index) = specs.iter().position(|spec| spec.node == primary) {
            reveal_row(&panel.scroll, index, row_height);
        }
    });
}

/// The items of the context menu for what it was opened on.
fn menu_items(state: &EditorState) -> Vec<voxel_gui::MenuItem<AppMessage>> {
    let entries = voxel_authoring::document::create_entries(state.context.registry.schema_set());
    let context = &state.context;
    let has_selection = context
        .documents
        .current()
        .is_some_and(|document| !document.selection().is_empty());
    let can_paste =
        !context.clipboard.entities.is_empty() || !context.clipboard.instances.is_empty();
    let filtered = with_panel(|panel| !panel.query().is_empty());
    match with_panel(|panel| panel.menu_target.get()) {
        MenuTarget::Node(_) if filtered => {
            super::hierarchy_menu::edit_items(has_selection, can_paste)
        }
        MenuTarget::Node(_) => node_menu(&entries, has_selection, can_paste),
        _ => root_menu(&entries, can_paste),
    }
}

/// Builds the hierarchy panel.
pub fn view(state: &EditorState) -> View {
    sync_expansion(state);
    let theme = &state.theme;
    let Some(document) = state.context.documents.current() else {
        return Box::new(
            v_flex()
                .p(8.0)
                .child(voxel_gui::text("No document open").disabled()),
        );
    };
    pick_up_rename_request(state);
    let specs = row_specs(state, document);
    let row_height = tree_row_height(theme);
    reveal_primary(document, &specs, row_height);
    let count = specs.len();
    let row_theme = theme.clone();
    let scroll = with_panel(|panel| panel.scroll.clone());
    let list = row_list::<AppMessage, _>(LIST_FOCUS, scroll, count, row_height, move |index| {
        build_row(&specs[index], &row_theme)
    })
    .on_key(|event| key_command(event).map(|command| wrap(Message::Key(command))))
    .on_background_click(|_| wrap(Message::ClearSelection))
    .on_background_context(|event| {
        with_panel(|panel| panel.menu.borrow_mut().open_at(event.position));
        wrap(Message::MenuOn(MenuTarget::Background))
    });
    let menu = with_panel(|panel| panel.menu.clone());
    let listing = context_menu(menu, list, menu_items(state), wrap(Message::MenuClosed));
    Box::new(
        v_flex()
            .h_full()
            .child(toolbar(state))
            .child(div().grow().overflow_hidden().child(listing)),
    )
}
