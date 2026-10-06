//! What a window is created with, how it is presented, and what can fail.

use std::fmt;

use winit::error::{EventLoopError, OsError};

/// How a window starts out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowMode {
    /// At its requested size.
    #[default]
    Windowed,
    /// Maximized.
    Maximized,
    /// Covering the whole display.
    Fullscreen,
}

/// How a window is created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowDescriptor {
    /// The window title.
    pub title: String,
    /// Initial width in logical pixels.
    pub width: u32,
    /// Initial height in logical pixels.
    pub height: u32,
    /// How the window starts out.
    pub mode: WindowMode,
    /// Whether the user may resize the window.
    pub resizable: bool,
    /// Whether the window has no decorations.
    pub borderless: bool,
    /// Whether the window stays above others.
    pub always_on_top: bool,
    /// The native handle of a foreign window to embed in; honoured on X11 and
    /// Windows. Zero embeds nowhere.
    pub embed_parent: u64,
    /// Whether this program parks other processes' windows over its own, which
    /// asks for the X11 backend where both X11 and Wayland are available.
    pub embed_host: bool,
}

impl Default for WindowDescriptor {
    /// A resizable 1152 by 648 window titled "Voxel".
    fn default() -> Self {
        Self {
            title: "Voxel".to_owned(),
            width: 1152,
            height: 648,
            mode: WindowMode::Windowed,
            resizable: true,
            borderless: false,
            always_on_top: false,
            embed_parent: 0,
            embed_host: false,
        }
    }
}

/// Window presentation mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    /// A decorated window.
    #[default]
    Windowed,
    /// A window without decorations, covering the desktop when it is as large
    /// as the display.
    Borderless,
    /// A window covering the whole display.
    Fullscreen,
}

/// A width and height in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplaySize {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
}

/// How the cursor is presented and constrained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorMode {
    /// Shown and free.
    #[default]
    Visible,
    /// Hidden and held in place; movement arrives as relative motion.
    Captured,
    /// Shown and kept inside the window.
    Confined,
}

/// Mouse cursor appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    /// The standard pointer.
    #[default]
    Arrow,
    /// The text insertion beam.
    TextInput,
    /// Move in any direction.
    ResizeAll,
    /// Resize up and down.
    ResizeVertical,
    /// Resize left and right.
    ResizeHorizontal,
    /// Resize along the diagonal rising to the right.
    ResizeDiagonalUp,
    /// Resize along the diagonal falling to the right.
    ResizeDiagonalDown,
    /// A pointing hand over something clickable.
    Hand,
    /// The action under the cursor is not allowed.
    NotAllowed,
}

impl CursorShape {
    /// The shape with this number by stable discriminant; the last one for any number
    /// past the end, as the mapping always did.
    pub fn from_id(id: u32) -> Self {
        match id {
            0 => Self::Arrow,
            1 => Self::TextInput,
            2 => Self::ResizeAll,
            3 => Self::ResizeVertical,
            4 => Self::ResizeHorizontal,
            5 => Self::ResizeDiagonalUp,
            6 => Self::ResizeDiagonalDown,
            7 => Self::Hand,
            _ => Self::NotAllowed,
        }
    }
}

/// A rectangle in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowRect {
    /// Distance from the window's left edge.
    pub x: i32,
    /// Distance from the window's top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// Why a display mode could not be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayError {
    /// A windowed or borderless mode needs a size that is not zero.
    EmptySize,
    /// The platform did not give the window the requested size.
    SizeRefused,
}

impl fmt::Display for DisplayError {
    /// Describes the refusal.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySize => write!(f, "window size must be positive"),
            Self::SizeRefused => write!(f, "the window did not reach the requested size"),
        }
    }
}

impl std::error::Error for DisplayError {}

/// Why another process's window could not be placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbedError {
    /// This windowing system cannot embed foreign windows.
    Unsupported,
    /// The process has no top-level window to embed yet.
    NoWindow,
    /// The windowing system refused a request.
    Refused,
}

impl fmt::Display for EmbedError {
    /// Describes the failure.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "embedding foreign windows is not supported here"),
            Self::NoWindow => write!(f, "the process has no window to embed"),
            Self::Refused => write!(f, "the windowing system refused the request"),
        }
    }
}

impl std::error::Error for EmbedError {}

/// What can stop a window from being created.
#[derive(Debug)]
pub enum WindowError {
    /// The window size is not positive.
    EmptySize,
    /// The event loop could not be created or failed while running.
    EventLoop(EventLoopError),
    /// The operating system refused to create the window.
    Window(OsError),
    /// The event loop never asked for a window.
    NeverResumed,
}

impl fmt::Display for WindowError {
    /// Writes the failing step followed by winit's own message.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySize => write!(f, "Window size must be positive"),
            Self::EventLoop(error) => write!(f, "event loop failed: {error}"),
            Self::Window(error) => write!(f, "window creation failed: {error}"),
            Self::NeverResumed => write!(f, "the windowing system never became ready"),
        }
    }
}

impl std::error::Error for WindowError {}
