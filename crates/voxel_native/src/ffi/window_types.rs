//! The `repr(C)` structs of the window calls, mirrored by the structs of
//! `engine/platform/window/window_bridge.hpp`. Each size is asserted here and
//! by a `static_assert` there.

/// Mirrors `WindowBridgeConfig`: how a window is created.
#[repr(C)]
pub struct WindowConfigC {
    /// The first byte of the UTF-8 title.
    pub title: *const u8,
    /// The length of the title in bytes.
    pub title_length: usize,
    /// Initial width in logical pixels.
    pub width: i32,
    /// Initial height in logical pixels.
    pub height: i32,
    /// 0 windowed, 1 maximized, 2 fullscreen.
    pub mode: u32,
    /// Bit 0 resizable, 1 borderless, 2 always on top, 3 embed host.
    pub flags: u32,
    /// The native handle of a foreign window to embed in, or zero.
    pub embed_handle: u64,
}

/// Mirrors `WindowBridgeEvent`: one window event. Text and dropped paths are
/// not in it: they come out through the payload buffer of the same call.
#[repr(C)]
pub struct EventC {
    /// The `EventKind` number.
    pub kind: u32,
    /// The `PhysicalKey` number of a key event.
    pub key: u32,
    /// The Unicode scalar the key types, or zero.
    pub character: u32,
    /// The mouse button number of a button event.
    pub button: u32,
    /// One when a key or button went down.
    pub pressed: u32,
    /// One when a key event is an automatic repeat.
    pub repeat: u32,
    /// The modifier bits held.
    pub modifiers: u32,
    /// The number of payload bytes written.
    pub payload_length: u32,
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
}

/// Mirrors `WindowBridgeMetrics`: the sizes and state of a window.
#[repr(C)]
pub struct MetricsC {
    /// Width in logical pixels.
    pub width: i32,
    /// Height in logical pixels.
    pub height: i32,
    /// Width in physical pixels.
    pub pixel_width: i32,
    /// Height in physical pixels.
    pub pixel_height: i32,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Bit 0 focused, bit 1 minimized.
    pub flags: u32,
}

/// Mirrors `WindowBridgeSize`: a width and a height.
#[repr(C)]
pub struct SizeC {
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

/// Mirrors `WindowBridgeRect`: a rectangle in window pixels.
#[repr(C)]
pub struct RectC {
    /// Distance from the left edge.
    pub x: i32,
    /// Distance from the top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// Mirrors `WindowBridgeDialog`: a file dialog request.
#[repr(C)]
pub struct DialogC {
    /// 0 open file, 1 save file, 2 open folder.
    pub kind: u32,
    /// One when several paths may be chosen.
    pub allow_many: u32,
    /// The first byte of the UTF-8 title.
    pub title: *const u8,
    /// The length of the title.
    pub title_length: usize,
    /// The first byte of the UTF-8 start directory.
    pub directory: *const u8,
    /// The length of the start directory.
    pub directory_length: usize,
    /// The filters as `name NUL pattern NUL` repeated.
    pub filters: *const u8,
    /// The length of the filters in bytes.
    pub filters_length: usize,
}

/// The size of [`WindowConfigC`], asserted against `sizeof(WindowBridgeConfig)`.
const _: () = assert!(size_of::<WindowConfigC>() == 40);
/// The size of [`EventC`], asserted against `sizeof(WindowBridgeEvent)`.
const _: () = assert!(size_of::<EventC>() == 56);
/// The size of [`MetricsC`], asserted against `sizeof(WindowBridgeMetrics)`.
const _: () = assert!(size_of::<MetricsC>() == 24);
/// The size of [`SizeC`], asserted against `sizeof(WindowBridgeSize)`.
const _: () = assert!(size_of::<SizeC>() == 8);
/// The size of [`RectC`], asserted against `sizeof(WindowBridgeRect)`.
const _: () = assert!(size_of::<RectC>() == 16);
/// The size of [`DialogC`], asserted against `sizeof(WindowBridgeDialog)`.
const _: () = assert!(size_of::<DialogC>() == 56);
