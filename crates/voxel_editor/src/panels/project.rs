//! The project panel: the folder tree and the files of the open project, with
//! creation, rename, delete, duplicate and reveal dialogs, drag and drop of
//! assets into folders and into the hierarchy, and a search.

use std::cell::{Cell, RefCell};

use voxel_gui::{
    Axis, Element, ExpandState, FieldHandle, FocusId, Ghost, Interactive, MenuHandle, MenuItem,
    PaneSize, RowZones, ScrollHandle, SplitHandle, Styled, Tone, TreeModel, button, context_menu,
    dialog, div, field, field_state, h_flex, icon_button, icons, menu_item, menu_separator,
    menu_state, row_list, scroll_state, split, split_state, submenu, text, tree_row,
    tree_row_height, v_flex,
};
use voxel_project::{Entry, EntryKind};

use super::payload::Dragged;
use super::project_logic::{
    ModalKind, absolute_of, child_folders, color_for, commit_create_behavior,
    commit_create_document, commit_create_folder, commit_delete, commit_rename, duplicate_entry,
    files_in, glyph_for, is_document_entry, is_editable_entry, is_placeable_entry, move_entry,
    name_of, open_entry, parent_of, place, repair_conflicts, rescan, search_matches, validate_name,
};
use super::registry::View;
use crate::app::actions::EditorAction;
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;

/// What a context menu of the panel was opened on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MenuTarget {
    /// A folder, by project-relative path.
    Folder(String),
    /// A file, by project-relative path.
    File(String),
    /// The empty part of the file list.
    #[default]
    Contents,
}

/// The dialog that is open.
#[derive(Clone, Debug)]
struct Modal {
    /// What it does.
    kind: ModalKind,
    /// The entry it acts on, for rename and delete.
    target: String,
    /// The folder it creates in.
    folder: String,
    /// The reason the last attempt failed.
    error: Option<String>,
}

/// The state of the panel.
struct ProjectPanel {
    /// The project revision whose saved folder state is loaded.
    revision: Cell<u64>,
    /// The folder whose files are listed.
    folder: RefCell<String>,
    /// The selected entry.
    selected: RefCell<String>,
    /// The folders that are open in the tree.
    open: RefCell<ExpandState<String>>,
    /// The search text.
    filter: FieldHandle,
    /// The name typed in a dialog.
    name: FieldHandle,
    /// The dialog, while there is one.
    modal: RefCell<Option<Modal>>,
    /// The scroll of the folder tree.
    tree_scroll: ScrollHandle,
    /// The scroll of the file list.
    list_scroll: ScrollHandle,
    /// The sizes of the tree and the list.
    sizes: SplitHandle,
    /// The context menu.
    menu: MenuHandle,
    /// What the context menu is on.
    target: RefCell<MenuTarget>,
    /// The menu of the Create button.
    create_menu: MenuHandle,
}

impl ProjectPanel {
    /// A panel at the project root with nothing selected.
    fn new() -> Self {
        Self {
            revision: Cell::new(u64::MAX),
            folder: RefCell::new(String::new()),
            selected: RefCell::new(String::new()),
            open: RefCell::new(ExpandState::new()),
            filter: field_state("", false),
            name: field_state("", false),
            modal: RefCell::new(None),
            tree_scroll: scroll_state(),
            list_scroll: scroll_state(),
            sizes: split_state(vec![PaneSize::Px(170.0), PaneSize::Weight(1.0)]),
            menu: menu_state(),
            target: RefCell::new(MenuTarget::Contents),
            create_menu: menu_state(),
        }
    }
}

thread_local! {
    /// The state of the panel.
    static PANEL: ProjectPanel = ProjectPanel::new();
}

/// The name of the keyboard focus of the search field.
const FILTER_FOCUS: FocusId = FocusId::named("project.filter");
/// The name of the keyboard focus of the dialog's field.
const NAME_FOCUS: FocusId = FocusId::named("project.name");
/// The name of the keyboard focus of the folder tree.
const TREE_FOCUS: FocusId = FocusId::named("project.tree");
/// The name of the keyboard focus of the file list.
const LIST_FOCUS: FocusId = FocusId::named("project.list");

/// A message of the project panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Show the files of a folder.
    SelectFolder(String),
    /// Open or close a folder in the tree.
    ToggleFolder(String, bool),
    /// Select an entry of the file list.
    SelectEntry(String),
    /// Open a file, or enter a folder, of the file list.
    OpenEntry(String),
    /// Add an asset to the open document.
    Place(String),
    /// Open a file in an outside program.
    OpenExternal(String),
    /// Move an asset into a folder.
    MoveInto {
        /// The asset.
        asset: String,
        /// The destination folder.
        folder: String,
    },
    /// Copy a file beside itself.
    Duplicate(String),
    /// Show an entry in the file manager.
    Reveal(String),
    /// Open a dialog.
    BeginModal {
        /// The dialog.
        kind: ModalKind,
        /// The entry it acts on.
        target: String,
        /// The folder it creates in.
        folder: String,
    },
    /// The dialog was confirmed.
    ConfirmModal,
    /// The dialog was cancelled.
    CancelModal,
    /// A context menu opened on something.
    MenuOn(MenuTarget),
    /// The context menu closed.
    MenuClosed,
    /// Scan the project again.
    Rescan,
    /// Give clashing identities new ones.
    RepairConflicts,
}

/// Wraps a project message as an application message.
fn wrap(message: Message) -> AppMessage {
    AppMessage::Panel(super::Message::Project(message))
}

/// Runs a function on the state of the panel.
fn with_panel<T>(action: impl FnOnce(&ProjectPanel) -> T) -> T {
    PANEL.with(action)
}

/// Loads the project's selected and expanded folders after a project change.
fn sync_folders(state: &EditorState) {
    with_panel(|panel| {
        if panel.revision.get() == state.context.project_revision {
            return;
        }
        panel.revision.set(state.context.project_revision);
        let folders = state.context.project_tree.folders();
        let mut open = panel.open.borrow_mut();
        open.collapse_all();
        for folder in &state.context.project_state.open_folders {
            if folders.iter().any(|entry| entry.relative == *folder) {
                open.set(folder, true);
            }
        }
        let current = &state.context.project_state.current_folder;
        *panel.folder.borrow_mut() = if folders.iter().any(|entry| entry.relative == *current) {
            current.clone()
        } else {
            String::new()
        };
    });
}

/// Saves the selected and expanded folders in per-project editor state.
fn save_folders(state: &mut EditorState) {
    with_panel(|panel| {
        let open = panel.open.borrow();
        state.context.project_state.open_folders = state
            .context
            .project_tree
            .folders()
            .iter()
            .filter(|entry| open.is_expanded(&entry.relative))
            .map(|entry| entry.relative.clone())
            .collect();
        state.context.project_state.current_folder = panel.folder.borrow().clone();
    });
}

/// The entry of a file by path.
fn find_file(state: &EditorState, relative: &str) -> Option<Entry> {
    state
        .context
        .project_tree
        .files()
        .iter()
        .find(|entry| entry.relative == relative)
        .cloned()
}

/// Opens a dialog with its initial name.
fn begin_modal(kind: ModalKind, target: String, folder: String) {
    with_panel(|panel| {
        let initial = if kind == ModalKind::Rename {
            name_of(&target)
        } else {
            kind.initial_name().to_owned()
        };
        let mut field = panel.name.borrow_mut();
        field.edit.set_text(&initial);
        field.edit.select_all();
        *panel.modal.borrow_mut() = Some(Modal {
            kind,
            target,
            folder,
            error: None,
        });
    });
}

/// Runs the open dialog's action; the dialog closes on success and shows the
/// error otherwise.
fn confirm_modal(state: &mut EditorState) {
    let Some(modal) = with_panel(|panel| panel.modal.borrow().clone()) else {
        return;
    };
    let wanted = with_panel(|panel| panel.name.borrow().edit.text().to_owned());
    let current = with_panel(|panel| panel.folder.borrow().clone());
    let context = &mut state.context;
    let result = match modal.kind {
        ModalKind::NewFolder => commit_create_folder(context, &modal.folder, &wanted),
        ModalKind::NewBehavior => commit_create_behavior(context, &wanted),
        ModalKind::Rename => commit_rename(context, &modal.target, &wanted),
        ModalKind::Delete => commit_delete(context, &modal.target, &current).map(|folder| {
            with_panel(|panel| *panel.folder.borrow_mut() = folder);
        }),
        kind => match kind.document() {
            Some(document) => commit_create_document(context, &modal.folder, &wanted, document),
            None => Ok(()),
        },
    };
    with_panel(|panel| match result {
        Ok(()) => *panel.modal.borrow_mut() = None,
        Err(problem) => {
            if let Some(open) = panel.modal.borrow_mut().as_mut() {
                open.error = Some(problem);
            }
        }
    });
}

/// Applies a project message.
pub fn update(state: &mut EditorState, message: Message) {
    sync_folders(state);
    match message {
        Message::SelectFolder(folder) => with_panel(|panel| *panel.folder.borrow_mut() = folder),
        Message::ToggleFolder(folder, open) => {
            with_panel(|panel| panel.open.borrow_mut().set(&folder, open));
        }
        Message::SelectEntry(entry) => with_panel(|panel| *panel.selected.borrow_mut() = entry),
        Message::OpenEntry(relative) => {
            if let Some(entry) = find_file(state, &relative) {
                open_entry(&mut state.context, &entry);
            } else {
                with_panel(|panel| {
                    panel.open.borrow_mut().set(&parent_of(&relative), true);
                    *panel.folder.borrow_mut() = relative;
                });
            }
        }
        Message::Place(relative) => place(&mut state.context, &relative),
        Message::OpenExternal(relative) => {
            let absolute = absolute_of(state.context.project_tree.root(), &relative);
            if !voxel_window::open_path(&absolute) {
                state
                    .context
                    .console
                    .error(format!("Could not open {relative}"));
            }
        }
        Message::MoveInto { asset, folder } => move_entry(&mut state.context, &asset, &folder),
        Message::Duplicate(relative) => {
            if let Some(entry) = find_file(state, &relative) {
                duplicate_entry(&mut state.context, &entry);
            }
        }
        Message::Reveal(relative) => {
            let absolute = absolute_of(state.context.project_tree.root(), &relative);
            let _ = voxel_window::reveal_path(&absolute);
        }
        Message::BeginModal {
            kind,
            target,
            folder,
        } => begin_modal(kind, target, folder),
        Message::ConfirmModal => confirm_modal(state),
        Message::CancelModal => with_panel(|panel| *panel.modal.borrow_mut() = None),
        Message::MenuOn(target) => {
            with_panel(|panel| {
                if let MenuTarget::Folder(path) | MenuTarget::File(path) = &target {
                    *panel.selected.borrow_mut() = path.clone();
                }
                *panel.target.borrow_mut() = target;
            });
        }
        Message::MenuClosed => with_panel(|panel| {
            panel.menu.borrow_mut().close();
            panel.create_menu.borrow_mut().close();
        }),
        Message::Rescan => rescan(&mut state.context),
        Message::RepairConflicts => {
            repair_conflicts(&mut state.context);
        }
    }
    save_folders(state);
}

/// The creation entries of a folder.
fn create_items(folder: &str) -> Vec<MenuItem<AppMessage>> {
    let item = |label: &str, kind: ModalKind| {
        menu_item(
            label,
            wrap(Message::BeginModal {
                kind,
                target: String::new(),
                folder: folder.to_owned(),
            }),
        )
    };
    vec![
        item("Folder", ModalKind::NewFolder),
        menu_separator(),
        item("Scene", ModalKind::NewScene),
        item("Prefab", ModalKind::NewPrefab),
        item("Interface", ModalKind::NewUi),
        item("Animation", ModalKind::NewAnimation),
        item("Particle Effect", ModalKind::NewParticles),
        item("Audio Resource", ModalKind::NewAudioResource),
        menu_separator(),
        item("Behaviour (Rust)", ModalKind::NewBehavior),
    ]
}

/// The context menu of a folder.
fn folder_items(relative: &str) -> Vec<MenuItem<AppMessage>> {
    vec![
        submenu("Create", create_items(relative)),
        menu_separator(),
        menu_item(
            "Rename",
            wrap(Message::BeginModal {
                kind: ModalKind::Rename,
                target: relative.to_owned(),
                folder: String::new(),
            }),
        ),
        menu_item(
            "Delete",
            wrap(Message::BeginModal {
                kind: ModalKind::Delete,
                target: relative.to_owned(),
                folder: String::new(),
            }),
        ),
        menu_separator(),
        menu_item(
            "Show in Explorer",
            wrap(Message::Reveal(relative.to_owned())),
        ),
    ]
}

/// The context menu of a file.
fn file_items(entry: &Entry) -> Vec<MenuItem<AppMessage>> {
    let relative = entry.relative.clone();
    let mut items = Vec::new();
    if is_document_entry(entry.kind) {
        items.push(menu_item(
            "Open",
            AppMessage::action_with(EditorAction::OpenDocument, relative.clone()),
        ));
    }
    if is_editable_entry(entry.kind) {
        items.push(menu_item(
            "Open in Editor",
            wrap(Message::OpenExternal(relative.clone())),
        ));
    }
    if is_placeable_entry(entry.kind) {
        items.push(menu_item(
            "Add to document",
            wrap(Message::Place(relative.clone())),
        ));
    }
    items.push(menu_separator());
    items.push(menu_item(
        "Rename",
        wrap(Message::BeginModal {
            kind: ModalKind::Rename,
            target: relative.clone(),
            folder: String::new(),
        }),
    ));
    items.push(menu_item(
        "Duplicate",
        wrap(Message::Duplicate(relative.clone())),
    ));
    items.push(menu_item(
        "Delete",
        wrap(Message::BeginModal {
            kind: ModalKind::Delete,
            target: relative.clone(),
            folder: String::new(),
        }),
    ));
    items.push(menu_separator());
    items.push(menu_item(
        "Show in Explorer",
        wrap(Message::Reveal(relative)),
    ));
    items
}

/// The context menu of the empty part of the file list.
fn contents_items(folder: &str) -> Vec<MenuItem<AppMessage>> {
    vec![
        submenu("Create", create_items(folder)),
        menu_item("Show in Explorer", wrap(Message::Reveal(folder.to_owned()))),
    ]
}

/// Opens the context menu on something when the secondary button goes down.
fn open_menu(position: voxel_gui::Point, target: MenuTarget) -> AppMessage {
    with_panel(|panel| panel.menu.borrow_mut().open_at(position));
    wrap(Message::MenuOn(target))
}

/// One row of the folder tree.
#[derive(Clone)]
struct FolderRow {
    /// The folder; empty for the project root.
    relative: String,
    /// The words.
    label: String,
    /// How deep the row is.
    depth: usize,
    /// Whether it has subfolders, and whether they are shown.
    branch: Option<bool>,
    /// Whether it is the folder being listed.
    selected: bool,
}

/// The rows of the folder tree.
fn folder_rows(state: &EditorState) -> Vec<FolderRow> {
    let folders = state.context.project_tree.folders();
    let mut model = TreeModel::<String>::new();
    with_panel(|panel| {
        let open = panel.open.borrow();
        model.push(String::new(), 0, true, true);
        push_folders(&mut model, folders, &open, "", 1);
        let current = panel.folder.borrow();
        model
            .items()
            .iter()
            .map(|item| FolderRow {
                relative: item.key.clone(),
                label: if item.key.is_empty() {
                    state.context.project.name.clone()
                } else {
                    name_of(&item.key)
                },
                depth: item.depth,
                branch: (item.has_children && !item.key.is_empty()).then_some(item.expanded),
                selected: *current == item.key,
            })
            .collect()
    })
}

/// Adds the folders below a folder, and below the open ones, to a model.
fn push_folders(
    model: &mut TreeModel<String>,
    folders: &[Entry],
    open: &ExpandState<String>,
    parent: &str,
    depth: usize,
) {
    for folder in child_folders(folders, parent) {
        let has_children = !child_folders(folders, &folder.relative).is_empty();
        let expanded = has_children && open.is_expanded(&folder.relative);
        model.push(folder.relative.clone(), depth, has_children, expanded);
        if expanded {
            push_folders(model, folders, open, &folder.relative, depth + 1);
        }
    }
}

/// The element of a folder tree row.
fn folder_row_element(row: &FolderRow, theme: &voxel_gui::Theme) -> Box<dyn Element<AppMessage>> {
    let relative = row.relative.clone();
    let mut element = tree_row::<AppMessage>(row.depth, row.label.clone())
        .selected(row.selected)
        .icon(if row.relative.is_empty() || row.branch == Some(true) {
            icons::FOLDER_OPEN
        } else {
            icons::FOLDER
        })
        .icon_color(theme.palette.text_secondary);
    if let Some(open) = row.branch {
        let toggled = relative.clone();
        element = element
            .branch(open)
            .on_toggle(move |open, _| wrap(Message::ToggleFolder(toggled.clone(), open)));
    }
    let clicked = relative.clone();
    let dropped = relative.clone();
    let menu_for = relative.clone();
    let is_root = relative.is_empty();
    element = element
        .on_click_with(move |_| wrap(Message::SelectFolder(clicked.clone())))
        .on_drop::<Dragged>(
            RowZones::INSIDE,
            |dragged| matches!(dragged, Dragged::Asset(_)),
            move |dragged, _| match dragged {
                Dragged::Asset(asset) => wrap(Message::MoveInto {
                    asset: asset.clone(),
                    folder: dropped.clone(),
                }),
                Dragged::Nodes(_) => wrap(Message::MenuClosed),
            },
        );
    if !is_root {
        element = element.on_secondary_click_with(move |event| {
            open_menu(event.position, MenuTarget::Folder(menu_for.clone()))
        });
    }
    Box::new(element)
}

/// One row of the file list.
#[derive(Clone)]
struct ContentRow {
    /// The path.
    relative: String,
    /// The words.
    label: String,
    /// The kind.
    kind: EntryKind,
    /// Whether it is selected.
    selected: bool,
}

/// The rows of the file list: the subfolders and files of the folder, or the
/// files matching the search ordered by score.
fn content_rows(state: &EditorState) -> Vec<ContentRow> {
    let tree = &state.context.project_tree;
    with_panel(|panel| {
        let query = panel.filter.borrow().edit.text().to_owned();
        let selected = panel.selected.borrow().clone();
        let make = |entry: &Entry, label: String| ContentRow {
            relative: entry.relative.clone(),
            label,
            kind: entry.kind,
            selected: selected == entry.relative,
        };
        if !query.is_empty() {
            return search_matches(tree.files(), &query)
                .into_iter()
                .map(|entry| make(entry, entry.relative.clone()))
                .collect();
        }
        let folder = panel.folder.borrow();
        let mut rows: Vec<ContentRow> = child_folders(tree.folders(), &folder)
            .into_iter()
            .map(|entry| make(entry, format!("{}/", name_of(&entry.relative))))
            .collect();
        rows.extend(
            files_in(tree.files(), &folder)
                .into_iter()
                .map(|entry| make(entry, name_of(&entry.relative))),
        );
        rows
    })
}

/// The element of a file list row.
fn content_row_element(row: &ContentRow, theme: &voxel_gui::Theme) -> Box<dyn Element<AppMessage>> {
    let relative = row.relative.clone();
    let is_folder = row.kind == EntryKind::Folder;
    let clicked = relative.clone();
    let opened = relative.clone();
    let menu_for = relative.clone();
    let mut element = tree_row::<AppMessage>(0, row.label.clone())
        .selected(row.selected)
        .icon(glyph_for(row.kind))
        .icon_color(color_for(row.kind, theme))
        .tone(if is_folder {
            Tone::Secondary
        } else {
            Tone::Primary
        })
        .on_click_with(move |_| wrap(Message::SelectEntry(clicked.clone())))
        .on_double_click(wrap(Message::OpenEntry(opened)))
        .on_secondary_click_with(move |event| {
            let target = if is_folder {
                MenuTarget::Folder(menu_for.clone())
            } else {
                MenuTarget::File(menu_for.clone())
            };
            open_menu(event.position, target)
        });
    if is_folder {
        let dropped = relative.clone();
        element = element.on_drop::<Dragged>(
            RowZones::INSIDE,
            |dragged| matches!(dragged, Dragged::Asset(_)),
            move |dragged, _| match dragged {
                Dragged::Asset(asset) => wrap(Message::MoveInto {
                    asset: asset.clone(),
                    folder: dropped.clone(),
                }),
                Dragged::Nodes(_) => wrap(Message::MenuClosed),
            },
        );
    } else {
        element = element.drag_source(
            Dragged::Asset(relative.clone()),
            Ghost::label(relative).with_icon(glyph_for(row.kind)),
        );
    }
    Box::new(element)
}

/// The context menu items for what the menu was opened on.
fn menu_items(state: &EditorState) -> Vec<MenuItem<AppMessage>> {
    let folder = with_panel(|panel| panel.folder.borrow().clone());
    match with_panel(|panel| panel.target.borrow().clone()) {
        MenuTarget::Folder(path) => folder_items(&path),
        MenuTarget::File(path) => find_file(state, &path)
            .map(|entry| file_items(&entry))
            .unwrap_or_default(),
        MenuTarget::Contents => contents_items(&folder),
    }
}

/// The Create and rescan buttons and the search field.
fn toolbar(state: &EditorState) -> impl Element<AppMessage> + use<> {
    let folder = with_panel(|panel| panel.folder.borrow().clone());
    let watching = state.context.project_tree.watching();
    let (menu, filter) = with_panel(|panel| (panel.create_menu.clone(), panel.filter.clone()));
    let opener = menu.clone();
    let create = context_menu(
        menu,
        button::<AppMessage>("Create")
            .icon(icons::PLUS)
            .on_click_with(move |event| {
                opener.borrow_mut().open_at(event.position);
                wrap(Message::MenuOn(MenuTarget::Contents))
            }),
        create_items(&folder),
        wrap(Message::MenuClosed),
    );
    h_flex()
        .items_center()
        .gap(4.0)
        .p(4.0)
        .child(create)
        .child(
            icon_button::<AppMessage>(icons::REFRESH)
                .tooltip(if watching {
                    "Rescan the project (watching for changes)"
                } else {
                    "Rescan the project (not watching)"
                })
                .on_click(wrap(Message::Rescan)),
        )
        .child(
            div()
                .grow()
                .child(field::<AppMessage>(FILTER_FOCUS, filter).placeholder("Search")),
        )
}

/// The warning bar shown while two assets share an identity.
fn conflict_bar(state: &EditorState) -> Option<impl Element<AppMessage> + use<>> {
    let clashes = state.context.assets.index().duplicates();
    let first = clashes.first()?;
    let palette = state.theme.palette;
    Some(
        h_flex()
            .items_center()
            .gap(6.0)
            .px(6.0)
            .py(3.0)
            .bg(palette.title_bar)
            .child(icon_glyph(icons::WARNING))
            .child(
                div()
                    .grow()
                    .overflow_hidden()
                    .child(text(format!("{} ({} clash(es))", first, clashes.len())).small()),
            )
            .child(button::<AppMessage>("Repair").on_click(wrap(Message::RepairConflicts))),
    )
}

/// A warning-coloured icon.
fn icon_glyph(glyph: char) -> impl Element<AppMessage> + use<> {
    voxel_gui::icon(glyph).tone(Tone::Warning)
}

/// The dialog, while one is open.
fn modal_dialog(state: &EditorState) -> Option<impl Element<AppMessage> + use<>> {
    let modal = with_panel(|panel| panel.modal.borrow().clone())?;
    let root = state.context.project_tree.root().to_path_buf();
    let mut shown = dialog(
        modal.kind.title(),
        wrap(Message::ConfirmModal),
        wrap(Message::CancelModal),
    )
    .error(modal.error.clone());
    if modal.kind == ModalKind::Delete {
        shown = shown
            .line(format!("Delete {}?", modal.target))
            .note("This cannot be undone.")
            .confirm_label("Delete");
    } else {
        let name = with_panel(|panel| panel.name.clone());
        if modal.kind == ModalKind::NewBehavior {
            shown =
                shown.note("Writes a Rust behaviour into src/behaviors and builds the project.");
        }
        shown = shown.field(NAME_FOCUS, name);
        let kind = modal.kind;
        let folder = modal.folder.clone();
        let target = modal.target.clone();
        shown = shown.validate(move |typed| validate_name(kind, typed, &root, &folder, &target));
        if modal.kind == ModalKind::NewBehavior {
            shown = shown.hint(voxel_project::type_key);
        }
    }
    Some(shown.build(&state.theme))
}

/// Builds the project panel.
pub fn view(state: &EditorState) -> View {
    sync_folders(state);
    if state.context.project_tree.root().as_os_str().is_empty() {
        return Box::new(v_flex().p(8.0).child(text("No project open").disabled()));
    }
    let theme = &state.theme;
    let row_height = tree_row_height(theme);
    let folders = folder_rows(state);
    let contents = content_rows(state);
    let current = with_panel(|panel| panel.folder.borrow().clone());
    let (tree_scroll, list_scroll, sizes) = with_panel(|panel| {
        (
            panel.tree_scroll.clone(),
            panel.list_scroll.clone(),
            panel.sizes.clone(),
        )
    });
    let tree_theme = theme.clone();
    let tree = row_list::<AppMessage, _>(
        TREE_FOCUS,
        tree_scroll,
        folders.len(),
        row_height,
        move |index| folder_row_element(&folders[index], &tree_theme),
    );
    let list_theme = theme.clone();
    let count = contents.len();
    let list =
        row_list::<AppMessage, _>(LIST_FOCUS, list_scroll, count, row_height, move |index| {
            content_row_element(&contents[index], &list_theme)
        })
        .on_background_context(|event| open_menu(event.position, MenuTarget::Contents));
    let menu = with_panel(|panel| panel.menu.clone());
    let listing = context_menu(menu, list, menu_items(state), wrap(Message::MenuClosed));
    let right = v_flex()
        .h_full()
        .child(
            div().px(6.0).py(2.0).child(
                text(if current.is_empty() {
                    "/".to_owned()
                } else {
                    current
                })
                .small()
                .secondary(),
            ),
        )
        .child(div().grow().overflow_hidden().child(listing));
    let body = split::<AppMessage>(Axis::Horizontal, sizes)
        .pane(100.0, tree)
        .pane(160.0, right);
    Box::new(
        v_flex()
            .h_full()
            .child(toolbar(state))
            .maybe_child(conflict_bar(state))
            .child(div().grow().overflow_hidden().child(body))
            .maybe_child(modal_dialog(state)),
    )
}
