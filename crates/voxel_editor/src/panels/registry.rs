//! The panel plug-in interface: what a panel declares so the layout can place
//! it, list it in the View menu, and ask it for its interface.
//!
//! A panel is a [`PanelEntry`]: an id, a title, an icon, the slot it sits in,
//! a `view` that builds its elements from the editor state, and optionally an
//! `update` for the [`super::Message::Custom`] payloads it sends itself. The
//! built-in panels are listed by [`builtin_panels`]; a subsystem adds its own
//! with [`PanelRegistry::add`].

use std::any::Any;
use std::collections::HashMap;

use voxel_gui::Element;

use crate::app::message::Message;
use crate::app::settings::UserSettings;
use crate::app::state::EditorState;

/// The interface a panel builds.
pub type View = Box<dyn Element<Message>>;

/// Where a panel sits in the fixed layout. Panels of a slot share it as tabs.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Slot {
    /// The column left of the viewport.
    Left,
    /// The column right of the viewport.
    Right,
    /// The strip below the viewport.
    Bottom,
}

/// Builds the interface of a panel.
pub type ViewFn = fn(&EditorState) -> View;

/// Handles a payload a panel sent to itself.
pub type UpdateFn = fn(&mut EditorState, &dyn Any);

/// Reads whether a panel is shown from the settings.
pub type VisibleFn = fn(&UserSettings) -> bool;

/// Writes whether a panel is shown to the settings.
pub type SetVisibleFn = fn(&mut UserSettings, bool);

/// A panel as the layout sees it.
#[derive(Clone, Copy)]
pub struct PanelEntry {
    /// The stable name of the panel.
    pub id: &'static str,
    /// The words on its tab and in the View menu.
    pub title: &'static str,
    /// The glyph on its tab.
    pub icon: char,
    /// Where it sits.
    pub slot: Slot,
    /// Builds its interface.
    pub view: ViewFn,
    /// Handles the payloads it sent to itself.
    pub update: Option<UpdateFn>,
    /// Whether it is shown.
    pub visible: VisibleFn,
    /// Shows or hides it.
    pub set_visible: Option<SetVisibleFn>,
    /// Whether the View menu and the settings list it.
    pub listed: bool,
    /// Whether it starts closed in the default arrangement.
    pub initially_hidden: bool,
}

impl PanelEntry {
    /// A panel that is always shown.
    pub fn new(
        id: &'static str,
        title: &'static str,
        icon: char,
        slot: Slot,
        view: ViewFn,
    ) -> Self {
        Self {
            id,
            title,
            icon,
            slot,
            view,
            update: None,
            visible: |_| true,
            set_visible: None,
            listed: true,
            initially_hidden: false,
        }
    }

    /// The panel, left out of the View menu and the settings.
    #[must_use]
    pub const fn unlisted(mut self) -> Self {
        self.listed = false;
        self
    }

    /// The panel, closed until the user or a request opens it.
    #[must_use]
    pub const fn hidden_at_first(mut self) -> Self {
        self.initially_hidden = true;
        self
    }

    /// The panel, handling its own payloads.
    #[must_use]
    pub const fn with_update(mut self, update: UpdateFn) -> Self {
        self.update = Some(update);
        self
    }

    /// The panel, shown and hidden through the settings.
    #[must_use]
    pub const fn with_visibility(mut self, visible: VisibleFn, set: SetVisibleFn) -> Self {
        self.visible = visible;
        self.set_visible = Some(set);
        self
    }
}

/// The panels of the editor, in the order they are listed.
#[derive(Clone, Default)]
pub struct PanelRegistry {
    /// The entries in order.
    entries: Vec<PanelEntry>,
}

impl PanelRegistry {
    /// The registry of the built-in panels.
    pub fn builtin() -> Self {
        Self {
            entries: super::builtin_panels(),
        }
    }

    /// Adds a panel; a panel with the same id is replaced.
    pub fn add(&mut self, entry: PanelEntry) {
        match self.entries.iter_mut().find(|known| known.id == entry.id) {
            Some(known) => *known = entry,
            None => self.entries.push(entry),
        }
    }

    /// Every panel.
    pub fn entries(&self) -> &[PanelEntry] {
        &self.entries
    }

    /// The panel with an id.
    pub fn find(&self, id: &str) -> Option<&PanelEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The panels the View menu and the settings list.
    pub fn listed(&self) -> impl Iterator<Item = &PanelEntry> {
        self.entries.iter().filter(|entry| entry.listed)
    }

    /// The shown panels of a slot, in order.
    pub fn visible_in<'a>(
        &'a self,
        slot: Slot,
        settings: &'a UserSettings,
    ) -> impl Iterator<Item = &'a PanelEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.slot == slot && (entry.visible)(settings))
    }
}

/// Which panel of each slot is showing.
#[derive(Clone, Debug, Default)]
pub struct TabState {
    /// The panel chosen for each slot.
    chosen: HashMap<Slot, &'static str>,
}

impl TabState {
    /// Chooses the panel a slot shows.
    pub fn choose(&mut self, slot: Slot, panel: &'static str) {
        self.chosen.insert(slot, panel);
    }

    /// Forgets every choice, so each slot shows its first panel.
    pub fn reset(&mut self) {
        self.chosen.clear();
    }

    /// The panel a slot shows: the chosen one when it is shown, else the first
    /// shown.
    pub fn active(
        &self,
        registry: &PanelRegistry,
        settings: &UserSettings,
        slot: Slot,
    ) -> Option<&'static str> {
        let chosen = self.chosen.get(&slot).copied();
        let shown: Vec<&'static str> = registry
            .visible_in(slot, settings)
            .map(|entry| entry.id)
            .collect();
        chosen
            .filter(|id| shown.contains(id))
            .or_else(|| shown.first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The built-in panels are listed once each and sit in a slot.
    #[test]
    fn builtin_panels_are_unique() {
        let registry = PanelRegistry::builtin();
        let mut ids: Vec<&str> = registry.entries().iter().map(|entry| entry.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len());
        assert!(registry.find("hierarchy").is_some());
        assert!(registry.find("console").is_some());
    }

    /// A hidden panel is not offered and the next one shows instead.
    #[test]
    fn hidden_panels_fall_back() {
        let registry = PanelRegistry::builtin();
        let mut settings = UserSettings::default();
        let mut tabs = TabState::default();
        tabs.choose(Slot::Bottom, "profiler");
        settings.show_profiler = true;
        assert_eq!(
            tabs.active(&registry, &settings, Slot::Bottom),
            Some("profiler")
        );
        settings.show_profiler = false;
        assert_ne!(
            tabs.active(&registry, &settings, Slot::Bottom),
            Some("profiler")
        );
    }
}
