//! What the inspector keeps between frames: the state of its widgets, the
//! gesture being tracked, the copied component and which sections are folded.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use voxel_document::{ComponentRecord, EntityDocument};
use voxel_gui::{
    ColorState, ComboState, DragState, FieldHandle, FocusId, MenuState, ScrollHandle, States,
    field_state, scroll_state,
};

use super::property_table_edit::EditTracker;

/// The state of the widgets that remember something, by widget id.
#[derive(Default)]
pub struct WidgetStates {
    /// Drag value boxes and the text typed into them.
    pub drags: States<DragState>,
    /// Combo boxes: open, highlight, search text.
    pub combos: States<ComboState>,
    /// Colour pickers.
    pub colors: States<ColorState>,
    /// Context menus.
    pub menus: States<MenuState>,
    /// Text fields by id.
    fields: RefCell<HashMap<FocusId, FieldHandle>>,
}

impl WidgetStates {
    /// The text field named `id`, showing `value`.
    pub fn field(&self, id: FocusId, value: &str) -> FieldHandle {
        let handle = self
            .fields
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| field_state(value, false))
            .clone();
        handle.borrow_mut().edit.set_text(value);
        handle
    }
}

/// A prefab read from disk for the override list, with the time the file had.
pub struct CachedPrefab {
    /// The modification time of the file when it was read.
    pub stamp: Option<SystemTime>,
    /// The prefab, or why it could not be read.
    pub content: Result<EntityDocument, String>,
}

/// The inspector panel's state.
pub struct InspectorState {
    /// The state of its widgets.
    pub widgets: WidgetStates,
    /// The gesture being tracked.
    pub tracker: EditTracker,
    /// The copied component.
    pub clipboard: Option<ComponentRecord>,
    /// The last refusal, shown under the components.
    pub notice: String,
    /// The sections whose state differs from their default.
    pub toggled: HashSet<String>,
    /// Where the panel is scrolled.
    pub scroll: ScrollHandle,
    /// Whether the Add Component popup is open.
    pub add_open: bool,
    /// The search text of the Add Component popup.
    pub add_filter: FieldHandle,
    /// Where the Add Component list is scrolled.
    pub add_scroll: ScrollHandle,
    /// Whether a scene settings gesture is open, and whether it has already
    /// pushed its undo entry.
    pub settings_gesture: Option<bool>,
    /// Prefabs read from disk, by project path.
    pub prefabs: RefCell<HashMap<String, CachedPrefab>>,
}

impl Default for InspectorState {
    /// A panel with every section in its default state.
    fn default() -> Self {
        Self {
            widgets: WidgetStates::default(),
            tracker: EditTracker::default(),
            clipboard: None,
            notice: String::new(),
            toggled: HashSet::new(),
            scroll: scroll_state(),
            add_open: false,
            add_filter: field_state("", false),
            add_scroll: scroll_state(),
            settings_gesture: None,
            prefabs: RefCell::new(HashMap::new()),
        }
    }
}

impl InspectorState {
    /// Whether a section is open, given whether it starts open.
    pub fn is_open(&self, section: &str, default_open: bool) -> bool {
        default_open != self.toggled.contains(section)
    }

    /// Opens a closed section or closes an open one.
    pub fn toggle(&mut self, section: &str) {
        if !self.toggled.remove(section) {
            self.toggled.insert(section.to_owned());
        }
    }
}
