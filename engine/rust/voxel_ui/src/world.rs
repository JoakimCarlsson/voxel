//! Every control, interface and theme, and the notifications waiting to be
//! taken. Controls live in one arena whatever interface they belong to, so a
//! control can be built before it is placed anywhere.

use std::sync::Arc;

use voxel_slot::{Handle, SlotMap};

use crate::control::Control;
use crate::drawlist::ListPainter;
use crate::event::{Note, NoteKind};
use crate::geometry::Rect;
use crate::kind::{Kind, new_kind};
use crate::painter::{NullPainter, Painter};
use crate::theme::Theme;

/// What an interface keeps beyond its controls: where input is, what is open
/// and what it draws with.
pub struct UiState {
    /// The root control, which fills the viewport.
    pub root: Handle,
    /// The theme used when no control or ancestor sets one.
    pub theme: Option<Handle>,
    /// What the interface measures and draws with.
    pub painter: Arc<dyn Painter>,
    /// The recording painter, once the interface draws to a renderer.
    pub list: Option<Arc<ListPainter>>,
    /// The rectangle the root fills.
    pub viewport: Rect,
    /// Whether input is processed.
    pub interactive: bool,
    /// Whether the tree needs laying out.
    pub layout_dirty: bool,
    /// The open popups, topmost last.
    pub popups: Vec<Handle>,
    /// The control the pointer is over.
    pub hovered: Option<Handle>,
    /// The control a held button went down on.
    pub mouse_focus: Option<Handle>,
    /// The control with keyboard focus.
    pub key_focus: Option<Handle>,
    /// The button that went down on the mouse focus.
    pub mouse_focus_button: u8,
    /// Whether a button is held.
    pub mouse_held: bool,
    /// Whether game input should be held back from the pointer.
    pub wants_mouse: bool,
    /// Whether game input should be held back from the keyboard.
    pub wants_keyboard: bool,
}

/// Every control, interface and theme.
#[derive(Default)]
pub struct World {
    /// The controls.
    pub(crate) controls: SlotMap<Control>,
    /// The interfaces.
    pub(crate) uis: SlotMap<UiState>,
    /// The themes.
    pub(crate) themes: SlotMap<Theme>,
    /// What happened to controls since the notes were last taken.
    pub(crate) notes: Vec<Note>,
}

impl World {
    /// An empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// A new control of the kind a code names, not placed anywhere. A scroll
    /// container comes with its two bars.
    pub fn create_control(&mut self, kind_code: u32, vertical: bool) -> Handle {
        let id = self
            .controls
            .insert(Control::new(new_kind(kind_code, vertical)));
        if kind_code == 17 {
            let horizontal = self.create_control(8, false);
            let vertical_bar = self.create_control(8, true);
            if let Some(control) = self.control_mut(horizontal) {
                control.name = b"horizontal_scroll".to_vec();
            }
            if let Some(control) = self.control_mut(vertical_bar) {
                control.name = b"vertical_scroll".to_vec();
            }
            self.add_child(id, horizontal);
            self.add_child(id, vertical_bar);
            if let Some(Kind::Scroll(data)) = self.control_mut(id).map(|control| &mut control.kind)
            {
                data.horizontal_bar = Some(horizontal);
                data.vertical_bar = Some(vertical_bar);
            }
        }
        id
    }

    /// A new control of a kind, not placed anywhere.
    pub fn create_control_of(&mut self, kind: Kind) -> Handle {
        self.controls.insert(Control::new(kind))
    }

    /// The control a handle names.
    pub fn control(&self, id: Handle) -> Option<&Control> {
        self.controls.get(id)
    }

    /// The control a handle names, to change.
    pub fn control_mut(&mut self, id: Handle) -> Option<&mut Control> {
        self.controls.get_mut(id)
    }

    /// Whether a handle names a live control.
    pub fn is_live(&self, id: Handle) -> bool {
        self.controls.contains(id)
    }

    /// The interface a control belongs to.
    pub fn ui_of(&self, id: Handle) -> Option<Handle> {
        self.controls.get(id)?.ui
    }

    /// The interface state a handle names.
    pub fn ui(&self, ui: Handle) -> Option<&UiState> {
        self.uis.get(ui)
    }

    /// The interface state a handle names, to change.
    pub fn ui_mut(&mut self, ui: Handle) -> Option<&mut UiState> {
        self.uis.get_mut(ui)
    }

    /// What a control measures and draws with: its interface's painter, or
    /// the null painter when it is not in one.
    pub fn painter_of(&self, id: Handle) -> Arc<dyn Painter> {
        self.ui_of(id).and_then(|ui| self.uis.get(ui)).map_or_else(
            || Arc::new(NullPainter) as Arc<dyn Painter>,
            |state| Arc::clone(&state.painter),
        )
    }

    /// Records that something happened to a control.
    pub fn note(&mut self, node: Handle, kind: NoteKind, value: f64, index: u64, text: Vec<u8>) {
        self.notes.push(Note {
            node,
            kind,
            value,
            index,
            text,
        });
    }

    /// Records a notification that carries no payload.
    pub fn note_plain(&mut self, node: Handle, kind: NoteKind) {
        self.note(node, kind, 0.0, 0, Vec::new());
    }

    /// The oldest notifications, up to `limit`, without taking them.
    pub fn peek_notes(&self, limit: usize) -> &[Note] {
        self.notes
            .get(..limit.min(self.notes.len()))
            .unwrap_or_default()
    }

    /// Drops the oldest `count` notifications.
    pub fn discard_notes(&mut self, count: usize) {
        let count = count.min(self.notes.len());
        self.notes.drain(..count);
    }

    /// The themes.
    pub fn themes(&self) -> &SlotMap<Theme> {
        &self.themes
    }

    /// The themes, to change.
    pub fn themes_mut(&mut self) -> &mut SlotMap<Theme> {
        &mut self.themes
    }

    /// How many notifications wait.
    pub fn pending_notes(&self) -> usize {
        self.notes.len()
    }

    /// Marks the interface a control belongs to for layout.
    pub fn queue_layout(&mut self, id: Handle) {
        if let Some(ui) = self.ui_of(id).and_then(|ui| self.uis.get_mut(ui)) {
            ui.layout_dirty = true;
        }
    }
}
