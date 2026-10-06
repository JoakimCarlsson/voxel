//! The events a pump collects, as plain data.

use crate::key::PhysicalKey;

/// A mouse button, numbered as the engine's `MouseButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum MouseButton {
    /// The left button.
    #[default]
    Left = 0,
    /// The wheel button.
    Middle = 1,
    /// The right button.
    Right = 2,
    /// The first side button, towards the user.
    Back = 3,
    /// The second side button, away from the user.
    Forward = 4,
}

/// The modifier keys held when an event happened, as a bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers(pub u32);

impl Modifiers {
    /// Either shift key.
    pub const SHIFT: u32 = 1;
    /// Either control key.
    pub const CONTROL: u32 = 2;
    /// Either alt key.
    pub const ALT: u32 = 4;
    /// Either super key.
    pub const SUPER: u32 = 8;

    /// Whether every bit of `mask` is set.
    pub fn contains(self, mask: u32) -> bool {
        self.0 & mask == mask
    }
}

/// What an [`Event`] reports, numbered by stable discriminants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum EventKind {
    /// Something asked the program to quit.
    #[default]
    Quit = 0,
    /// The user asked to close the window.
    CloseRequested = 1,
    /// The drawable area changed; `width` and `height` are its size in pixels.
    Resized = 2,
    /// The window was minimized.
    Minimized = 3,
    /// The window was restored from minimized.
    Restored = 4,
    /// The window became fully covered.
    Occluded = 5,
    /// The window became visible again.
    Exposed = 6,
    /// The window gained input focus.
    FocusGained = 7,
    /// The window lost input focus.
    FocusLost = 8,
    /// The pointer moved; `x` and `y` are its position in logical pixels and
    /// `dx` and `dy` the movement since the last event.
    PointerMoved = 9,
    /// The pointer entered the window.
    PointerEntered = 10,
    /// The pointer left the window.
    PointerLeft = 11,
    /// A mouse button changed; `button`, `pressed` and the position say how.
    MouseButton = 12,
    /// The wheel or touchpad scrolled; `dx` and `dy` are in lines, positive to
    /// the right and up.
    MouseWheel = 13,
    /// A physical key changed; `key`, `character`, `pressed` and `repeat` say how.
    Key = 14,
    /// Text was typed; `text` holds it.
    Text = 15,
    /// A file was dropped; `text` holds its path and `x` and `y` the position.
    FileDropped = 16,
    /// The display scale changed; `width` and `height` are the new pixel size.
    ScaleChanged = 17,
}

/// One thing that happened to the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// What happened.
    pub kind: EventKind,
    /// The physical key of a key event.
    pub key: PhysicalKey,
    /// The Unicode scalar the key types on the current layout, or zero.
    pub character: u32,
    /// The button of a mouse button event.
    pub button: MouseButton,
    /// Whether a key or button went down rather than up.
    pub pressed: bool,
    /// Whether a key event is an automatic repeat.
    pub repeat: bool,
    /// The modifiers held.
    pub modifiers: Modifiers,
    /// The horizontal position in logical pixels.
    pub x: f32,
    /// The vertical position in logical pixels.
    pub y: f32,
    /// The horizontal movement or scroll.
    pub dx: f32,
    /// The vertical movement or scroll.
    pub dy: f32,
    /// The width of a resize in physical pixels.
    pub width: u32,
    /// The height of a resize in physical pixels.
    pub height: u32,
    /// The typed text or dropped path.
    pub text: String,
}

impl Event {
    /// An event of a kind with every other field zero.
    pub fn of(kind: EventKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }
}
