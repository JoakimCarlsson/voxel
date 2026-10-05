//! Physical keys: the position of a key on the keyboard, whatever the layout.

use winit::keyboard::KeyCode;

/// Declares [`PhysicalKey`] and its mapping from winit's key codes. The numbers
/// are part of the C ABI and are mirrored by `PhysicalKey` in C++.
macro_rules! physical_keys {
    ($($name:ident = $value:literal => $winit:ident),* $(,)?) => {
        /// A physical key, identified by a stable number.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        #[repr(u16)]
        pub enum PhysicalKey {
            /// A key the engine does not name.
            #[default]
            Unknown = 0,
            $(
                #[doc = concat!("The ", stringify!($name), " key.")]
                $name = $value,
            )*
        }

        impl PhysicalKey {
            /// Maps a winit key code, or [`PhysicalKey::Unknown`] for one the
            /// engine does not name.
            pub fn from_winit(code: KeyCode) -> Self {
                match code {
                    $(KeyCode::$winit => Self::$name,)*
                    _ => Self::Unknown,
                }
            }
        }
    };
}

physical_keys! {
    A = 1 => KeyA,
    B = 2 => KeyB,
    C = 3 => KeyC,
    D = 4 => KeyD,
    E = 5 => KeyE,
    F = 6 => KeyF,
    G = 7 => KeyG,
    H = 8 => KeyH,
    I = 9 => KeyI,
    J = 10 => KeyJ,
    K = 11 => KeyK,
    L = 12 => KeyL,
    M = 13 => KeyM,
    N = 14 => KeyN,
    O = 15 => KeyO,
    P = 16 => KeyP,
    Q = 17 => KeyQ,
    R = 18 => KeyR,
    S = 19 => KeyS,
    T = 20 => KeyT,
    U = 21 => KeyU,
    V = 22 => KeyV,
    W = 23 => KeyW,
    X = 24 => KeyX,
    Y = 25 => KeyY,
    Z = 26 => KeyZ,
    Digit0 = 27 => Digit0,
    Digit1 = 28 => Digit1,
    Digit2 = 29 => Digit2,
    Digit3 = 30 => Digit3,
    Digit4 = 31 => Digit4,
    Digit5 = 32 => Digit5,
    Digit6 = 33 => Digit6,
    Digit7 = 34 => Digit7,
    Digit8 = 35 => Digit8,
    Digit9 = 36 => Digit9,
    F1 = 37 => F1,
    F2 = 38 => F2,
    F3 = 39 => F3,
    F4 = 40 => F4,
    F5 = 41 => F5,
    F6 = 42 => F6,
    F7 = 43 => F7,
    F8 = 44 => F8,
    F9 = 45 => F9,
    F10 = 46 => F10,
    F11 = 47 => F11,
    F12 = 48 => F12,
    Escape = 49 => Escape,
    Enter = 50 => Enter,
    Tab = 51 => Tab,
    Space = 52 => Space,
    Backspace = 53 => Backspace,
    Insert = 54 => Insert,
    Delete = 55 => Delete,
    Home = 56 => Home,
    End = 57 => End,
    PageUp = 58 => PageUp,
    PageDown = 59 => PageDown,
    Left = 60 => ArrowLeft,
    Right = 61 => ArrowRight,
    Up = 62 => ArrowUp,
    Down = 63 => ArrowDown,
    LeftShift = 64 => ShiftLeft,
    RightShift = 65 => ShiftRight,
    LeftControl = 66 => ControlLeft,
    RightControl = 67 => ControlRight,
    LeftAlt = 68 => AltLeft,
    RightAlt = 69 => AltRight,
    LeftSuper = 70 => SuperLeft,
    RightSuper = 71 => SuperRight,
    CapsLock = 72 => CapsLock,
    ScrollLock = 73 => ScrollLock,
    NumLock = 74 => NumLock,
    PrintScreen = 75 => PrintScreen,
    Pause = 76 => Pause,
    Menu = 77 => ContextMenu,
    Minus = 78 => Minus,
    Equal = 79 => Equal,
    LeftBracket = 80 => BracketLeft,
    RightBracket = 81 => BracketRight,
    Backslash = 82 => Backslash,
    Semicolon = 83 => Semicolon,
    Apostrophe = 84 => Quote,
    GraveAccent = 85 => Backquote,
    Comma = 86 => Comma,
    Period = 87 => Period,
    Slash = 88 => Slash,
    Keypad0 = 89 => Numpad0,
    Keypad1 = 90 => Numpad1,
    Keypad2 = 91 => Numpad2,
    Keypad3 = 92 => Numpad3,
    Keypad4 = 93 => Numpad4,
    Keypad5 = 94 => Numpad5,
    Keypad6 = 95 => Numpad6,
    Keypad7 = 96 => Numpad7,
    Keypad8 = 97 => Numpad8,
    Keypad9 = 98 => Numpad9,
    KeypadDecimal = 99 => NumpadDecimal,
    KeypadDivide = 100 => NumpadDivide,
    KeypadMultiply = 101 => NumpadMultiply,
    KeypadSubtract = 102 => NumpadSubtract,
    KeypadAdd = 103 => NumpadAdd,
    KeypadEnter = 104 => NumpadEnter,
    KeypadEqual = 105 => NumpadEqual,
}

impl PhysicalKey {
    /// The number of this key in the C ABI.
    pub fn id(self) -> u16 {
        self as u16
    }
}
