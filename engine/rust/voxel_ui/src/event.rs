//! Input events in, and the notifications a control raises out.

use voxel_slot::Handle;

use crate::geometry::Vec2;

/// The kind of an input event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// The pointer moved.
    MouseMotion,
    /// A mouse button went down or up.
    MouseButton,
    /// The wheel turned.
    MouseWheel,
    /// A key went down or up.
    Key,
    /// Text was typed.
    Text,
}

impl EventKind {
    /// The kind an integer names; motion for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::MouseButton,
            2 => Self::MouseWheel,
            3 => Self::Key,
            4 => Self::Text,
            _ => Self::MouseMotion,
        }
    }
}

/// The key codes the controls react to, numbered as the C++ `Key` is.
pub mod key {
    /// The letter A.
    pub const A: u8 = 1;
    /// Escape.
    pub const ESCAPE: u8 = 37;
    /// Enter.
    pub const ENTER: u8 = 38;
    /// Tab.
    pub const TAB: u8 = 39;
    /// Space.
    pub const SPACE: u8 = 40;
    /// Backspace.
    pub const BACKSPACE: u8 = 41;
    /// Delete.
    pub const DELETE: u8 = 43;
    /// Home.
    pub const HOME: u8 = 44;
    /// End.
    pub const END: u8 = 45;
    /// Left arrow.
    pub const LEFT: u8 = 48;
    /// Right arrow.
    pub const RIGHT: u8 = 49;
    /// Up arrow.
    pub const UP: u8 = 50;
    /// Down arrow.
    pub const DOWN: u8 = 51;
}

/// The left mouse button, numbered as the C++ `MouseButton` is.
pub const MOUSE_LEFT: u8 = 0;

/// An input event with positions in viewport and control space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// What happened; an integer of [`EventKind`].
    pub kind: u32,
    /// The pointer position in the viewport.
    pub position: Vec2,
    /// The pointer position relative to the receiving control.
    pub local: Vec2,
    /// The pointer movement.
    pub relative: Vec2,
    /// The wheel turn.
    pub wheel: Vec2,
    /// The mouse button of a button event.
    pub button: u8,
    /// The key of a key event.
    pub key: u8,
    /// Whether a button or key went down.
    pub pressed: bool,
    /// Whether a key press is a repeat.
    pub repeat: bool,
    /// Whether shift was held.
    pub shift: bool,
    /// Whether control was held.
    pub control: bool,
    /// Whether alt was held.
    pub alt: bool,
    /// The typed text of a text event.
    pub text: Vec<u8>,
}

impl Event {
    /// The kind of the event.
    pub fn kind(&self) -> EventKind {
        EventKind::from_index(self.kind)
    }
}

/// What a control tells its owner happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoteKind {
    /// A button was pressed.
    Pressed,
    /// A toggle button changed; the value is 1 when it is pressed.
    Toggled,
    /// A range changed to the value.
    ValueChanged,
    /// A line edit's text changed; the text is the new text.
    TextChanged,
    /// A line edit's text was submitted; the text is the text.
    TextSubmitted,
    /// A tab container changed to the index.
    TabChanged,
    /// A popup closed.
    PopupClosed,
    /// A menu item was selected; the index is the item.
    ItemSelected,
    /// A control changed size.
    Resized,
    /// A control gained keyboard focus.
    FocusEntered,
    /// A control lost keyboard focus.
    FocusExited,
    /// The pointer entered a control.
    MouseEntered,
    /// The pointer left a control.
    MouseExited,
    /// A control was removed.
    Destroyed,
}

impl NoteKind {
    /// The integer the C++ side reads the kind as.
    pub fn code(self) -> u32 {
        self as u32
    }
}

/// One thing that happened to a control, waiting to be taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The control it happened to.
    pub node: Handle,
    /// What happened.
    pub kind: NoteKind,
    /// A number the kind uses.
    pub value: f64,
    /// An index the kind uses.
    pub index: u64,
    /// Bytes of text the kind uses.
    pub text: Vec<u8>,
}
