//! The vocabulary of input: events as elements receive them, keyboard focus
//! identity, shortcuts and the clipboard.

use std::cell::RefCell;
use std::rc::Rc;

use crate::geometry::Point;

pub use voxel_window::{CursorShape, Modifiers, MouseButton, PhysicalKey};

/// A stable name for a keyboard focus target.
///
/// The tree is rebuilt every frame, so focus cannot be a pointer into it; the
/// caller names a focusable element with an id and the id survives rebuilds.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FocusId(pub u64);

impl FocusId {
    /// The id of a name, the same name always giving the same id.
    pub const fn named(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut hash = 0xCBF2_9CE4_8422_2325_u64;
        let mut index = 0;
        while index < bytes.len() {
            hash ^= bytes[index] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
            index += 1;
        }
        Self(hash)
    }

    /// The id of the `index`th item under this id, for rows of one list.
    pub const fn indexed(self, index: u64) -> Self {
        Self(
            (self.0 ^ index.wrapping_add(0x9E37_79B9_7F4A_7C15))
                .wrapping_mul(0x0000_0100_0000_01B3),
        )
    }
}

/// What the modifiers mean to an editor.
pub trait ModifiersExt {
    /// Whether shift is held.
    fn shift(self) -> bool;
    /// Whether control is held.
    fn ctrl(self) -> bool;
    /// Whether alt is held.
    fn alt(self) -> bool;
    /// Whether the platform's command key is held: control, or super.
    fn command(self) -> bool;
}

impl ModifiersExt for Modifiers {
    /// Whether shift is held.
    fn shift(self) -> bool {
        self.contains(Modifiers::SHIFT)
    }

    /// Whether control is held.
    fn ctrl(self) -> bool {
        self.contains(Modifiers::CONTROL)
    }

    /// Whether alt is held.
    fn alt(self) -> bool {
        self.contains(Modifiers::ALT)
    }

    /// Whether control or super is held.
    fn command(self) -> bool {
        self.contains(Modifiers::CONTROL) || self.contains(Modifiers::SUPER)
    }
}

/// A button press or release on a region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    /// Where the pointer is in the window.
    pub position: Point,
    /// The button.
    pub button: MouseButton,
    /// The modifiers held.
    pub modifiers: Modifiers,
    /// How many presses in a row landed here, one for a single click.
    pub clicks: u32,
}

/// The stage of a drag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DragPhase {
    /// The pointer moved past the threshold with the button held.
    Start,
    /// The pointer moved.
    Move,
    /// The button was released.
    End,
    /// The drag was abandoned, by Escape or by losing the window's focus.
    Cancel,
}

/// One step of a captured pointer drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragEvent {
    /// The stage.
    pub phase: DragPhase,
    /// Where the button went down.
    pub start: Point,
    /// Where the pointer is now.
    pub position: Point,
    /// The movement since the previous event of the drag.
    pub delta: Point,
    /// The modifiers held.
    pub modifiers: Modifiers,
    /// The button that is dragging.
    pub button: MouseButton,
}

impl DragEvent {
    /// The movement since the drag began.
    pub fn total(&self) -> Point {
        self.position - self.start
    }
}

/// A turn of the wheel or the touchpad over a region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelEvent {
    /// Where the pointer is.
    pub position: Point,
    /// The scroll in logical pixels, positive x to the right and positive y up.
    pub delta: Point,
    /// The modifiers held.
    pub modifiers: Modifiers,
}

/// A key going down or up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyEvent {
    /// The physical key.
    pub key: PhysicalKey,
    /// The character the key types on the current layout, if any.
    pub character: Option<char>,
    /// The modifiers held.
    pub modifiers: Modifiers,
    /// Whether the key went down rather than up.
    pub pressed: bool,
    /// Whether the event is an automatic repeat.
    pub repeat: bool,
}

/// A file dropped on the window.
#[derive(Clone, Debug, PartialEq)]
pub struct FileDropEvent {
    /// The path of the file.
    pub path: String,
    /// Where it was dropped.
    pub position: Point,
}

/// What a sink did with an input it was offered.
#[derive(Clone, Debug, PartialEq)]
pub enum Response<M> {
    /// Not for this sink; the input goes on to the next one.
    Ignored,
    /// Used up with nothing to tell the caller.
    Consumed,
    /// Used up, and the caller is told.
    Message(M),
}

/// A key chord that sends a message wherever the focus is.
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut<M> {
    /// The modifiers that must be held, exactly: a mask of the
    /// [`Modifiers`] constants.
    pub modifiers: u32,
    /// The key.
    pub key: PhysicalKey,
    /// What it sends.
    pub message: M,
    /// Whether holding the key repeats the shortcut.
    pub repeat: bool,
}

impl<M> Shortcut<M> {
    /// A shortcut of modifiers and a key.
    pub fn new(modifiers: u32, key: PhysicalKey, message: M) -> Self {
        Self {
            modifiers,
            key,
            message,
            repeat: false,
        }
    }

    /// The shortcut, repeating while the key is held.
    pub fn repeating(self) -> Self {
        Self {
            repeat: true,
            ..self
        }
    }

    /// Whether a key event is this shortcut.
    pub fn matches(&self, event: &KeyEvent) -> bool {
        event.pressed
            && event.key == self.key
            && event.modifiers.0 == self.modifiers
            && (self.repeat || !event.repeat)
    }

    /// Whether the shortcut types: no control, alt or super in it, so a text
    /// field in focus gets the key instead.
    pub fn is_plain(&self) -> bool {
        self.modifiers & (Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER) == 0
    }
}

/// Reading and writing the system clipboard, supplied by the caller.
#[derive(Clone)]
pub struct Clipboard {
    /// Reads the text on the clipboard.
    get: Rc<dyn Fn() -> Option<String>>,
    /// Replaces the text on the clipboard.
    set: Rc<dyn Fn(&str)>,
}

impl Clipboard {
    /// A clipboard over a pair of callbacks.
    pub fn new(get: impl Fn() -> Option<String> + 'static, set: impl Fn(&str) + 'static) -> Self {
        Self {
            get: Rc::new(get),
            set: Rc::new(set),
        }
    }

    /// A clipboard held in memory, for tests and headless runs.
    pub fn memory() -> Self {
        let cell = Rc::new(RefCell::new(None::<String>));
        let writer = cell.clone();
        Self::new(
            move || cell.borrow().clone(),
            move |text| *writer.borrow_mut() = Some(text.to_owned()),
        )
    }

    /// The text on the clipboard.
    pub fn text(&self) -> Option<String> {
        (self.get)()
    }

    /// Puts text on the clipboard.
    pub fn set_text(&self, text: &str) {
        (self.set)(text);
    }
}

impl Default for Clipboard {
    /// An in-memory clipboard.
    fn default() -> Self {
        Self::memory()
    }
}

impl std::fmt::Debug for Clipboard {
    /// Names the type; the callbacks have nothing to show.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Clipboard")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Equal names give equal ids and different names differ.
    #[test]
    fn focus_ids_are_stable() {
        assert_eq!(FocusId::named("rename"), FocusId::named("rename"));
        assert_ne!(FocusId::named("rename"), FocusId::named("filter"));
        let list = FocusId::named("rows");
        assert_ne!(list.indexed(0), list.indexed(1));
        assert_eq!(list.indexed(3), list.indexed(3));
    }

    /// A shortcut matches only its exact modifiers and ignores repeats unless asked.
    #[test]
    fn shortcut_matching() {
        let shortcut = Shortcut::new(Modifiers::CONTROL, PhysicalKey::S, 1);
        let mut event = KeyEvent {
            key: PhysicalKey::S,
            character: None,
            modifiers: Modifiers(Modifiers::CONTROL),
            pressed: true,
            repeat: false,
        };
        assert!(shortcut.matches(&event));
        event.modifiers = Modifiers(Modifiers::CONTROL | Modifiers::SHIFT);
        assert!(!shortcut.matches(&event));
        event.modifiers = Modifiers(Modifiers::CONTROL);
        event.repeat = true;
        assert!(!shortcut.matches(&event));
        assert!(shortcut.clone().repeating().matches(&event));
        assert!(!shortcut.is_plain());
        assert!(Shortcut::new(0, PhysicalKey::W, 1).is_plain());
    }

    /// The memory clipboard stores what is set.
    #[test]
    fn memory_clipboard_round_trips() {
        let clipboard = Clipboard::memory();
        assert_eq!(clipboard.text(), None);
        clipboard.set_text("hello");
        assert_eq!(clipboard.text().as_deref(), Some("hello"));
    }
}
