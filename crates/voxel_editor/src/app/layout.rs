//! The skeleton of the window: the menu bar, the dock of panels around the
//! viewport, the status bar and the dialogs over them, and the arrangement of
//! the dock kept in the user's configuration directory.
//!
//! The central node of the dock is pass-through: the viewport fills it, and the
//! world is drawn into the hole the viewport leaves, so nothing in the centre
//! may paint a background over it.

use std::path::Path;

use voxel_gui::{
    DockBuilder, DockMsg, DockPanel, DockState, DockTarget, Edge, Element, PanelId, Styled,
    TabItem, div, dock_view_with, tab_bar, v_flex,
};

use super::dialogs::{project_popup, prompt_popup, settings_popup};
use super::message::Message;
use super::publish::publish_popup;
use super::settings::UserSettings;
use super::state::EditorState;
use super::{menus, status};
use crate::panels::registry::{PanelEntry, PanelRegistry, Slot, View};
use crate::viewport;

/// The share of the height the bottom strip takes.
pub const BOTTOM_SHARE: f32 = 0.24;
/// The share of the width the right column takes of what the bottom leaves.
pub const RIGHT_SHARE: f32 = 0.25;
/// The share of the width the left column takes of what is then left.
pub const LEFT_SHARE: f32 = 0.20;
/// The share of the left column's height the project panel takes.
pub const PROJECT_SHARE: f32 = 0.45;
/// The name the document tab bar is known by in drags.
const DOCUMENT_BAR: u64 = 0x00D0_C000;
/// The order the panels of the bottom strip are tabbed in.
const BOTTOM_ORDER: [&str; 3] = ["console", "animation", "profiler"];

/// The place of a panel in the order of its slot.
fn slot_rank(entry: &PanelEntry) -> usize {
    match entry.slot {
        Slot::Bottom => BOTTOM_ORDER
            .iter()
            .position(|id| *id == entry.id)
            .unwrap_or(BOTTOM_ORDER.len()),
        _ => 0,
    }
}

/// Arranges the editor's panels the way the editor did: the hierarchy over
/// the project on the left, the inspector on the right and the console,
/// animation and profiler tabbed along the bottom, around the central node.
pub fn build_default_layout(builder: &mut DockBuilder, registry: &PanelRegistry) {
    let (bottom, rest) = builder.split(builder.root(), Edge::Bottom, BOTTOM_SHARE);
    let (right, rest) = builder.split(rest, Edge::Right, RIGHT_SHARE);
    let (left, _central) = builder.split(rest, Edge::Left, LEFT_SHARE);
    let (project, hierarchy) = builder.split(left, Edge::Bottom, PROJECT_SHARE);
    let mut entries: Vec<&PanelEntry> = registry.entries().iter().collect();
    entries.sort_by_key(|entry| slot_rank(entry));
    for entry in entries {
        let node = match (entry.slot, entry.id) {
            (Slot::Left, "project") => project,
            (Slot::Left, _) => hierarchy,
            (Slot::Right, _) => right,
            (Slot::Bottom, _) => bottom,
        };
        builder.dock(node, entry.id);
    }
}

/// The ids of every panel of a registry.
pub fn known_panels(registry: &PanelRegistry) -> Vec<PanelId> {
    registry
        .entries()
        .iter()
        .map(|entry| PanelId::new(entry.id))
        .collect()
}

/// Shows and hides the panels the settings say, leaving alone the panels that
/// have no setting.
pub fn sync_visibility(dock: &mut DockState, registry: &PanelRegistry, settings: &UserSettings) {
    for entry in registry.entries() {
        if entry.set_visible.is_none() {
            continue;
        }
        let id = PanelId::new(entry.id);
        let wanted = (entry.visible)(settings);
        if wanted != dock.is_visible(&id) {
            dock.set_visible(&id, wanted);
        }
    }
}

/// Closes the panels that start closed, remembering the tabs they sit with.
fn close_initially_hidden(dock: &mut DockState, registry: &PanelRegistry) {
    for entry in registry.entries() {
        if entry.initially_hidden {
            dock.close(&PanelId::new(entry.id));
        }
    }
}

/// The default arrangement of a registry's panels, with the hidden ones closed.
pub fn default_dock(registry: &PanelRegistry, settings: &UserSettings) -> DockState {
    let mut dock = DockState::from_builder(|builder| build_default_layout(builder, registry));
    dock.reconcile(&known_panels(registry));
    close_initially_hidden(&mut dock, registry);
    sync_visibility(&mut dock, registry, settings);
    dock
}

/// Puts the default arrangement back, forgetting where panels were moved.
pub fn reset_dock(dock: &mut DockState, registry: &PanelRegistry, settings: &UserSettings) {
    dock.reset(|builder| build_default_layout(builder, registry));
    dock.reconcile(&known_panels(registry));
    close_initially_hidden(dock, registry);
    sync_visibility(dock, registry, settings);
}

/// Reads the saved arrangement as it is. Returns none when there is no file,
/// and the reason when there is one that cannot be used. The panels of the
/// program are made to agree with it by [`adopt_panels`].
pub fn load_dock(path: &Path) -> Result<Option<DockState>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(problem) => return Err(format!("{}: {problem}", path.display())),
    };
    DockState::from_json(&text)
        .map(Some)
        .map_err(|problem| format!("{}: {problem}", path.display()))
}

/// Makes the arrangement agree with the panels the program has now. A panel
/// the arrangement lacks joins the tabs of a panel of its slot, or the first
/// group when its slot has none; with `prune` a panel the program no longer
/// has is dropped from the arrangement. The settings then open and close the
/// panels they govern.
pub fn adopt_panels(
    dock: &mut DockState,
    registry: &PanelRegistry,
    settings: &UserSettings,
    prune: bool,
) {
    let known = known_panels(registry);
    let had: Vec<PanelId> = dock
        .panels()
        .into_iter()
        .chain(dock.closed().iter().map(|closed| closed.panel.clone()))
        .collect();
    let mut keep = known.clone();
    if !prune {
        keep.extend(had.iter().cloned());
    }
    dock.reconcile(&keep);
    for entry in registry.entries() {
        let id = PanelId::new(entry.id);
        if had.contains(&id) {
            continue;
        }
        let mate = registry
            .entries()
            .iter()
            .filter(|other| other.slot == entry.slot && other.id != entry.id)
            .find_map(|other| dock.group_of(&PanelId::new(other.id)));
        if let Some(group) = mate {
            dock.place_closed(
                &id,
                DockTarget::Tabs {
                    group,
                    index: usize::MAX,
                },
            );
            if entry.initially_hidden {
                dock.close(&id);
            }
        }
    }
    sync_visibility(dock, registry, settings);
}

/// Writes the arrangement when it differs from `saved`, the text last written;
/// true when the file was written.
pub fn save_dock(path: &Path, dock: &DockState, saved: &mut String) -> bool {
    let text = dock.to_json();
    if text == *saved {
        return false;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(path, &text).is_err() {
        return false;
    }
    *saved = text;
    true
}

/// The tab bar of the open documents, none when nothing is open.
fn document_tabs(state: &EditorState) -> Option<impl Element<Message> + use<>> {
    let documents = state.context.documents.documents();
    if documents.is_empty() {
        return None;
    }
    let items = documents
        .iter()
        .map(|document| TabItem::new(document.title()).dirty(document.modified()))
        .collect();
    Some(
        tab_bar::<Message>(
            DOCUMENT_BAR,
            items,
            state.context.documents.current_index(),
            state.shell.document_tabs.clone(),
        )
        .on_select(Message::SelectDocument)
        .on_close(Message::CloseDocumentAt),
    )
}

/// The centre of the dock: the document tabs over the viewport.
fn centre(state: &EditorState) -> View {
    Box::new(
        v_flex()
            .full()
            .maybe_child(document_tabs(state))
            .child(viewport::ui::view(state)),
    )
}

/// The panel of an id as the dock shows it.
fn dock_panel(state: &EditorState, id: &PanelId, active: bool) -> DockPanel<Message> {
    let Some(entry) = state.panels.find(id.as_str()) else {
        return DockPanel::tab(id.as_str());
    };
    let panel = if active {
        DockPanel::new(entry.title, (entry.view)(state))
    } else {
        DockPanel::tab(entry.title)
    };
    panel.icon(entry.icon)
}

/// The whole window.
pub fn root(state: &EditorState) -> View {
    let dock = dock_view_with(
        &state.dock,
        &state.theme,
        Message::Dock,
        |id, active| dock_panel(state, id, active),
        Some(centre(state)),
    );
    let mut window = v_flex()
        .full()
        .child(menus::menu_bar_view(state))
        .child(div().grow().overflow_hidden().child(dock))
        .child(status::view(state));
    if let Some(popup) = prompt_popup(state) {
        window = window.child(popup);
    }
    if let Some(popup) = settings_popup(state) {
        window = window.child(popup);
    }
    if let Some(popup) = project_popup(state) {
        window = window.child(popup);
    }
    if let Some(popup) = publish_popup(state) {
        window = window.child(popup);
    }
    Box::new(window)
}

/// Applies a message of the dock to the arrangement and to the settings of the
/// panels it shows or hides; true when the arrangement is worth saving.
pub fn apply_dock(state: &mut EditorState, message: &DockMsg) -> bool {
    let changed = state.dock.apply(message);
    if let DockMsg::Close(id) = message
        && let Some(setter) = state
            .panels
            .find(id.as_str())
            .and_then(|entry| entry.set_visible)
    {
        setter(&mut state.context.settings, false);
    }
    if let DockMsg::Move { panel, .. } = message
        && let Some(setter) = state
            .panels
            .find(panel.as_str())
            .and_then(|entry| entry.set_visible)
    {
        setter(&mut state.context.settings, true);
    }
    changed
}

#[cfg(test)]
mod tests {
    use voxel_gui::{Point, Rect};

    use super::*;
    use crate::testing::ScratchDirectory;

    /// The area the geometry tests lay the dock out in.
    fn area() -> Rect {
        Rect::new(Point::ZERO, voxel_gui::Size::new(1600.0, 900.0))
    }

    /// The rectangle of the group holding a panel.
    fn rect_of(dock: &DockState, panel: &str) -> Rect {
        let layout = dock.layout(area(), 1.0);
        let group = dock.group_of(&PanelId::new(panel)).expect("panel docked");
        layout
            .groups
            .iter()
            .find(|(id, _)| *id == group)
            .map(|(_, rect)| *rect)
            .expect("group laid out")
    }

    /// The default arrangement has the editor's geometry: a bottom strip of
    /// 0.24 of the height, a right column of 0.25 and a left column of 0.20 of
    /// what is left, split 0.45 for the project.
    #[test]
    fn default_layout_geometry_matches_the_reference_layout() {
        let registry = PanelRegistry::builtin();
        let dock = default_dock(&registry, &UserSettings::default());
        let hierarchy = rect_of(&dock, "hierarchy");
        let project = rect_of(&dock, "project");
        let inspector = rect_of(&dock, "inspector");
        let console = rect_of(&dock, "console");
        let layout = dock.layout(area(), 1.0);
        assert!(
            (console.height() - 900.0 * BOTTOM_SHARE).abs() < 3.0,
            "{console:?}"
        );
        assert!((console.width() - 1600.0).abs() < 0.5);
        assert!(
            (inspector.width() - 1600.0 * RIGHT_SHARE).abs() < 3.0,
            "{inspector:?}"
        );
        let rest = 1600.0 * (1.0 - RIGHT_SHARE);
        assert!(
            (hierarchy.width() - rest * LEFT_SHARE).abs() < 3.0,
            "{hierarchy:?}"
        );
        let column = hierarchy.height() + project.height();
        assert!((project.height() / column - PROJECT_SHARE).abs() < 0.02);
        assert!(hierarchy.top() < project.top());
        assert!(hierarchy.right() <= layout.central.left() + 1.0);
        assert!(layout.central.right() <= inspector.left() + 1.0);
        assert!(layout.central.bottom() <= console.top() + 1.0);
        assert_eq!(
            dock.group_of(&PanelId::new("console")),
            dock.group_of(&PanelId::new("profiler"))
        );
    }

    /// The bottom strip is tabbed Console, Profiler, with Animation joining
    /// when opened.
    #[test]
    fn bottom_tabs_keep_their_order() {
        let registry = PanelRegistry::builtin();
        let dock = default_dock(&registry, &UserSettings::default());
        let group = dock.group_of(&PanelId::new("console")).expect("group");
        let (panels, active) = dock.group(group).expect("panels");
        let names: Vec<&str> = panels.iter().map(PanelId::as_str).collect();
        assert_eq!(names, ["console", "profiler"]);
        assert_eq!(active, 0);
    }

    /// Panels the settings hide start closed, and showing them again brings
    /// them back.
    #[test]
    fn visibility_flags_open_and_close_panels() {
        let registry = PanelRegistry::builtin();
        let mut settings = UserSettings {
            show_inspector: false,
            show_profiler: false,
            ..UserSettings::default()
        };
        let mut dock = default_dock(&registry, &settings);
        assert!(!dock.is_visible(&PanelId::new("inspector")));
        assert!(!dock.is_visible(&PanelId::new("profiler")));
        assert!(dock.is_visible(&PanelId::new("console")));
        settings.show_inspector = true;
        sync_visibility(&mut dock, &registry, &settings);
        assert!(dock.is_visible(&PanelId::new("inspector")));
        assert!(rect_of(&dock, "inspector").width() > 100.0);
    }

    /// An arrangement written to the file reads back the same, and an
    /// unchanged one is not written twice.
    #[test]
    fn layout_persists_and_reads_back() {
        let directory = ScratchDirectory::new("layout");
        let path = directory.path().join("config").join("layout.json");
        let registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        assert!(load_dock(&path).expect("no file").is_none());
        let mut dock = default_dock(&registry, &settings);
        dock.move_panel(
            &PanelId::new("inspector"),
            voxel_gui::DockTarget::Window(Edge::Left),
        );
        let mut saved = String::new();
        assert!(save_dock(&path, &dock, &mut saved));
        assert!(!save_dock(&path, &dock, &mut saved));
        let mut back = load_dock(&path).expect("readable").expect("present");
        adopt_panels(&mut back, &registry, &settings, true);
        assert_eq!(back.to_json(), dock.to_json());
        assert!(rect_of(&back, "inspector").left() < 1.0);
    }

    /// A file of another version is refused with a message naming both, and
    /// not replaced by a guess.
    #[test]
    fn another_version_is_refused() {
        let directory = ScratchDirectory::new("layout-version");
        let path = directory.path().join("layout.json");
        let registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        let text = default_dock(&registry, &settings)
            .to_json()
            .replace("\"version\": 1", "\"version\": 99")
            .replace("\"version\":1", "\"version\":99");
        std::fs::write(&path, &text).expect("write");
        let problem = load_dock(&path).expect_err("refused");
        assert!(problem.contains("99"), "{problem}");
        std::fs::write(&path, "not json").expect("write");
        assert!(load_dock(&path).is_err());
    }

    /// A panel the saved arrangement lacks joins its slot's tabs, and a panel
    /// the program lost is dropped.
    #[test]
    fn new_panels_join_their_slot_and_lost_ones_leave() {
        fn blank(_state: &EditorState) -> View {
            Box::new(voxel_gui::Empty)
        }
        let mut registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        let mut dock = default_dock(&registry, &settings);
        registry.add(PanelEntry::new(
            "extra",
            "Extra",
            voxel_gui::icons::ENTITY,
            Slot::Bottom,
            blank,
        ));
        adopt_panels(&mut dock, &registry, &settings, false);
        assert_eq!(
            dock.group_of(&PanelId::new("extra")),
            dock.group_of(&PanelId::new("console"))
        );
        let builtin = PanelRegistry::builtin();
        adopt_panels(&mut dock, &builtin, &settings, true);
        assert!(!dock.is_visible(&PanelId::new("extra")));
        assert!(dock.is_visible(&PanelId::new("hierarchy")));
    }

    /// The animation panel starts closed with the bottom tabs as its home, the
    /// View menu leaves out unlisted panels, and reopening puts it back.
    #[test]
    fn hidden_at_first_panels_start_closed_and_reopen_in_place() {
        let registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        let mut dock = default_dock(&registry, &settings);
        let animation = PanelId::new("animation");
        assert!(!dock.is_visible(&animation));
        assert!(dock.is_visible(&PanelId::new("console")));
        assert!(dock.reopen(&animation));
        assert_eq!(
            dock.group_of(&animation),
            dock.group_of(&PanelId::new("console"))
        );
        reset_dock(&mut dock, &registry, &settings);
        assert!(!dock.is_visible(&animation));
    }

    /// A panel the saved layout lacks and that starts hidden joins its slot
    /// closed.
    #[test]
    fn new_hidden_panels_join_closed() {
        fn blank(_state: &EditorState) -> View {
            Box::new(voxel_gui::Empty)
        }
        let mut registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        let mut dock = default_dock(&registry, &settings);
        registry.add(
            PanelEntry::new(
                "late",
                "Late",
                voxel_gui::icons::ENTITY,
                Slot::Bottom,
                blank,
            )
            .hidden_at_first(),
        );
        adopt_panels(&mut dock, &registry, &settings, false);
        let late = PanelId::new("late");
        assert!(!dock.is_visible(&late));
        assert!(dock.reopen(&late));
        assert_eq!(
            dock.group_of(&late),
            dock.group_of(&PanelId::new("console"))
        );
    }

    /// Resetting forgets moves and shows the default again.
    #[test]
    fn reset_restores_the_default() {
        let registry = PanelRegistry::builtin();
        let settings = UserSettings::default();
        let mut dock = default_dock(&registry, &settings);
        dock.move_panel(
            &PanelId::new("console"),
            voxel_gui::DockTarget::Window(Edge::Top),
        );
        assert_ne!(dock.to_json(), default_dock(&registry, &settings).to_json());
        reset_dock(&mut dock, &registry, &settings);
        assert_eq!(dock.to_json(), default_dock(&registry, &settings).to_json());
    }
}
