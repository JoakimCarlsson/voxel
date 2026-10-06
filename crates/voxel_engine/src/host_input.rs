//! The keys and mouse buttons a game binds actions to, and how the window's
//! events reach the input state and the interface.

use voxel_input::{Map, State};
use voxel_ui::geometry::Vec2;
use voxel_ui::{Event as InterfaceEvent, EventKind as InterfaceEventKind};
use voxel_window::{Event, EventKind, Modifiers, PhysicalKey};

pub use voxel_window::MouseButton;

/// How many mouse buttons the input tracks.
pub const MOUSE_BUTTON_COUNT: usize = 5;

/// Declares [`Key`], its count and its mapping from the window's physical keys.
/// The numbers are the ones the interface's key constants use.
macro_rules! keys {
    ($($name:ident),* $(,)?) => {
        /// A key actions are bound to, identified by its position on the
        /// keyboard whatever the layout.
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum Key {
            /// A key the engine does not name.
            Unknown = 0,
            $(
                #[doc = concat!("The ", stringify!($name), " key.")]
                $name,
            )*
        }

        impl Key {
            /// How many key codes the input tracks, counting [`Key::Unknown`].
            pub const COUNT: usize = [$(Self::$name),*].len() + 1;

            /// The key a window's physical key is, [`Key::Unknown`] for one the
            /// engine does not name.
            pub const fn from_physical(key: PhysicalKey) -> Self {
                match key {
                    $(PhysicalKey::$name => Self::$name,)*
                    _ => Self::Unknown,
                }
            }
        }
    };
}

keys! {
    A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    Escape, Enter, Tab, Space, Backspace, Insert, Delete, Home, End, PageUp, PageDown,
    Left, Right, Up, Down,
    LeftShift, RightShift, LeftControl, RightControl, LeftAlt, RightAlt,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
}

impl Key {
    /// The code the input map and state address the key by.
    pub const fn code(self) -> usize {
        self as usize
    }
}

/// An empty input map sized for every key and mouse button.
pub fn new_input_map() -> Map {
    Map::new(Key::COUNT, MOUSE_BUTTON_COUNT)
}

/// Whether an event is one the mouse produces.
const fn is_mouse_event(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::MouseButton | EventKind::PointerMoved | EventKind::MouseWheel
    )
}

/// Feeds a window event to the input state. When the interface owns the mouse
/// or the keyboard, the matching events release what is held instead.
pub fn apply_to_input(
    state: &mut State,
    map: &Map,
    event: &Event,
    interface_owns_mouse: bool,
    interface_owns_keyboard: bool,
) {
    if interface_owns_mouse && is_mouse_event(event.kind) {
        state.release_mouse_buttons(map);
        return;
    }
    if interface_owns_keyboard && event.kind == EventKind::Key {
        state.release_keys(map);
        return;
    }
    match event.kind {
        EventKind::Key => state.set_key(map, Key::from_physical(event.key).code(), event.pressed),
        EventKind::MouseButton => {
            state.set_mouse_button(map, usize::from(event.button as u8), event.pressed);
        }
        EventKind::PointerMoved => {
            state.set_mouse_position([event.x, event.y]);
            state.add_mouse_delta([event.dx, event.dy]);
        }
        EventKind::MouseWheel => state.add_wheel([event.dx, event.dy]),
        EventKind::FocusLost => state.release_all(map),
        _ => {}
    }
}

/// An interface event of a kind with the modifiers a window event held.
fn interface_event(kind: InterfaceEventKind, modifiers: Modifiers) -> InterfaceEvent {
    InterfaceEvent {
        kind: kind as u32,
        shift: modifiers.contains(Modifiers::SHIFT),
        control: modifiers.contains(Modifiers::CONTROL),
        alt: modifiers.contains(Modifiers::ALT),
        ..InterfaceEvent::default()
    }
}

/// The interface event a window event stands for, when it stands for one.
pub fn to_interface_event(event: &Event) -> Option<InterfaceEvent> {
    let position = Vec2::new(event.x, event.y);
    let motion = Vec2::new(event.dx, event.dy);
    match event.kind {
        EventKind::PointerMoved => Some(InterfaceEvent {
            position,
            relative: motion,
            ..interface_event(InterfaceEventKind::MouseMotion, event.modifiers)
        }),
        EventKind::MouseButton => Some(InterfaceEvent {
            button: event.button as u8,
            pressed: event.pressed,
            position,
            ..interface_event(InterfaceEventKind::MouseButton, event.modifiers)
        }),
        EventKind::MouseWheel => Some(InterfaceEvent {
            wheel: motion,
            position,
            ..interface_event(InterfaceEventKind::MouseWheel, event.modifiers)
        }),
        EventKind::Key => {
            let key = Key::from_physical(event.key);
            (key != Key::Unknown).then(|| InterfaceEvent {
                key: key as u8,
                pressed: event.pressed,
                repeat: event.repeat,
                ..interface_event(InterfaceEventKind::Key, event.modifiers)
            })
        }
        EventKind::Text => (!event.text.is_empty()).then(|| InterfaceEvent {
            text: event.text.clone().into_bytes(),
            ..interface_event(InterfaceEventKind::Text, event.modifiers)
        }),
        _ => None,
    }
}
