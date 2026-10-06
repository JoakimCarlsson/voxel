//! The window shared between the event pump, the renderer and the engine.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{CursorGrabMode, CursorIcon, Fullscreen};

use crate::config::{
    CursorMode, CursorShape, DisplayError, DisplayMode, DisplaySize, EmbedError, WindowRect,
};
use crate::embedding::{self, Embedder};
use crate::event::{Event, EventKind};

/// How many times a window is asked for a size before giving up.
const RESIZE_ATTEMPTS: usize = 4;

/// What the pump and the window both touch: the queue of events and whether the
/// cursor is captured.
#[derive(Default)]
pub(crate) struct Shared {
    /// The events the pump collected and nothing has taken yet.
    queue: Mutex<VecDeque<Event>>,
    /// Whether the cursor is captured, so raw motion becomes pointer motion.
    captured: AtomicBool,
    /// The cursor mode the program last asked for, which a focused window holds.
    cursor_mode: Mutex<CursorMode>,
}

impl Shared {
    /// Appends an event.
    pub(crate) fn push(&self, event: Event) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(event);
    }

    /// Takes the oldest event.
    pub(crate) fn pop(&self) -> Option<Event> {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }

    /// The payload size in bytes of the oldest event, or `None` without one.
    pub(crate) fn peek_payload_len(&self) -> Option<usize> {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .front()
            .map(|event| event.text.len())
    }

    /// Whether the cursor is captured.
    pub(crate) fn captured(&self) -> bool {
        self.captured.load(Ordering::Relaxed)
    }

    /// Records whether the cursor is captured.
    fn set_captured(&self, captured: bool) {
        self.captured.store(captured, Ordering::Relaxed);
    }

    /// The cursor mode the program last asked for.
    fn cursor_mode(&self) -> CursorMode {
        *self
            .cursor_mode
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Records the cursor mode the program asked for.
    fn set_cursor_mode(&self, mode: CursorMode) {
        *self
            .cursor_mode
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = mode;
    }
}

/// A window, usable from any thread: a renderer presents to it through the raw
/// handle traits and the engine drives it through the methods.
pub struct Window {
    /// The winit window.
    window: winit::window::Window,
    /// The state shared with the pump.
    shared: std::sync::Arc<Shared>,
    /// Places foreign windows over this one, where the windowing system allows it.
    embedder: Option<Mutex<Embedder>>,
}

impl Window {
    /// Wraps a created winit window.
    pub(crate) fn new(window: winit::window::Window, shared: std::sync::Arc<Shared>) -> Self {
        Self {
            embedder: embedding::connect(&window).map(Mutex::new),
            window,
            shared,
        }
    }

    /// The drawable area in physical pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// The scale factor of the window's display; one when it is not positive.
    pub fn scale_factor(&self) -> f32 {
        let scale = self.window.scale_factor() as f32;
        if scale > 0.0 { scale } else { 1.0 }
    }

    /// The drawable area in logical pixels, which is what pointer positions use.
    pub fn logical_size(&self) -> (f32, f32) {
        let (width, height) = self.pixel_size();
        let scale = self.scale_factor();
        (width as f32 / scale, height as f32 / scale)
    }

    /// Whether the window is minimized.
    pub fn is_minimized(&self) -> bool {
        self.window.is_minimized().unwrap_or(false)
    }

    /// Whether the window has input focus.
    pub fn is_focused(&self) -> bool {
        self.window.has_focus()
    }

    /// Hides and holds the cursor, confines it, or releases it. A grab the
    /// platform refuses is retried in the other grab mode. Returns whether a
    /// grab was applied.
    pub fn set_cursor_mode(&self, mode: CursorMode) -> bool {
        self.shared.set_cursor_mode(mode);
        self.shared.set_captured(mode == CursorMode::Captured);
        self.apply_cursor_mode(mode)
    }

    /// Holds the cursor again when the window gains focus, and lets it go when
    /// the window loses focus, so a window that cannot be reached by keyboard
    /// never keeps the pointer.
    pub fn follow_focus(&self, focused: bool) {
        let mode = if focused {
            self.shared.cursor_mode()
        } else {
            CursorMode::Visible
        };
        self.shared
            .set_captured(focused && mode == CursorMode::Captured);
        self.apply_cursor_mode(mode);
    }

    /// Takes keyboard focus for an embedded child window, which the window
    /// manager never gives it. Does nothing where the system does that itself.
    pub fn claim_input_focus(&self) {
        embedding::focus(&self.window);
    }

    /// Applies a cursor mode to the winit window.
    fn apply_cursor_mode(&self, mode: CursorMode) -> bool {
        let (visible, grabs): (bool, &[CursorGrabMode]) = match mode {
            CursorMode::Visible => (true, &[CursorGrabMode::None]),
            CursorMode::Captured => (false, &[CursorGrabMode::Locked, CursorGrabMode::Confined]),
            CursorMode::Confined => (true, &[CursorGrabMode::Confined, CursorGrabMode::Locked]),
        };
        let applied = grabs
            .iter()
            .any(|grab| self.window.set_cursor_grab(*grab).is_ok());
        self.window.set_cursor_visible(visible);
        applied
    }

    /// Sets the window title.
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Sets the cursor's appearance while it is over the window.
    pub fn set_cursor_shape(&self, shape: CursorShape) {
        self.window.set_cursor(cursor_icon(shape));
    }

    /// Unminimizes the window and asks for focus.
    pub fn raise(&self) {
        self.window.set_minimized(false);
        self.window.focus_window();
    }

    /// Allows or forbids input method composition.
    pub fn set_text_input(&self, enabled: bool) {
        self.window.set_ime_allowed(enabled);
    }

    /// Places the input method's candidate window at a rectangle in logical pixels.
    pub fn set_text_input_area(&self, x: f32, y: f32, width: f32, height: f32) {
        self.window.set_ime_cursor_area(
            winit::dpi::LogicalPosition::new(x, y),
            winit::dpi::LogicalSize::new(width, height),
        );
    }

    /// Queues a quit event, from any thread.
    pub fn request_quit(&self) {
        self.shared.push(Event::of(EventKind::Quit));
    }

    /// The native window handle: the X11 window id or the Win32 handle; zero
    /// elsewhere.
    pub fn native_handle(&self) -> u64 {
        let Ok(handle) = self.window.window_handle() else {
            return 0;
        };
        match handle.as_raw() {
            RawWindowHandle::Xlib(handle) => widen(handle.window),
            RawWindowHandle::Xcb(handle) => widen(handle.window.get()),
            RawWindowHandle::Win32(handle) => handle.hwnd.get() as u64,
            _ => 0,
        }
    }

    /// Leaves any fullscreen, then either fills the display or restyles and
    /// resizes the window and centres it.
    ///
    /// # Errors
    ///
    /// Returns [`DisplayError`] when the size is empty or the platform keeps
    /// refusing it.
    pub fn set_display_mode(
        &self,
        mode: DisplayMode,
        size: DisplaySize,
    ) -> Result<(), DisplayError> {
        let fills_display = mode == DisplayMode::Fullscreen
            || (mode == DisplayMode::Borderless && self.covers_display(size));
        self.window.set_fullscreen(None);
        if fills_display {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
            return Ok(());
        }
        if size.width == 0 || size.height == 0 {
            return Err(DisplayError::EmptySize);
        }
        self.window.set_decorations(mode == DisplayMode::Windowed);
        if !self.resize_until_reached(size) {
            return Err(DisplayError::SizeRefused);
        }
        self.center_on_display();
        Ok(())
    }

    /// The size of the display the window is on, zero without one.
    pub fn desktop_size(&self) -> DisplaySize {
        self.window
            .current_monitor()
            .or_else(|| self.window.primary_monitor())
            .map_or_else(DisplaySize::default, |monitor| DisplaySize {
                width: monitor.size().width,
                height: monitor.size().height,
            })
    }

    /// Whether another process's window can be embedded in this one.
    pub fn embedding_supported(&self) -> bool {
        self.embedder.is_some()
    }

    /// Parks the top-level window of a process over `rect`, given in logical
    /// pixels, showing or hiding it, and leaving the `cutouts` uncovered.
    /// Rectangles under eight physical pixels in either direction hide it.
    ///
    /// # Errors
    ///
    /// Returns [`EmbedError`] when embedding is unsupported, the process has no
    /// window yet or the windowing system refuses.
    pub fn place_embedded_window(
        &self,
        process_id: u64,
        rect: WindowRect,
        visible: bool,
        cutouts: &[WindowRect],
    ) -> Result<(), EmbedError> {
        let embedder = self.embedder.as_ref().ok_or(EmbedError::Unsupported)?;
        embedder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .place(process_id, rect, visible, cutouts, self.scale_factor())
    }

    /// Forgets a process's embedded window, which stays where it was left.
    pub fn release_embedded_window(&self, process_id: u64) {
        if let Some(embedder) = &self.embedder {
            embedder
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .release(process_id);
        }
    }

    /// Whether a window of this size would span the whole display.
    fn covers_display(&self, size: DisplaySize) -> bool {
        self.window.current_monitor().is_some_and(|monitor| {
            let monitor = monitor.size();
            size.width >= monitor.width && size.height >= monitor.height
        })
    }

    /// Resizes the window, asking again while the platform answers with another
    /// size. A platform that answers later through a resize event counts as
    /// having accepted.
    fn resize_until_reached(&self, size: DisplaySize) -> bool {
        (0..RESIZE_ATTEMPTS).any(|_| {
            self.window
                .request_inner_size(PhysicalSize::new(size.width, size.height))
                .is_none_or(|reached| reached.width == size.width && reached.height == size.height)
        })
    }

    /// Places the window's centre on the centre of its display.
    fn center_on_display(&self) {
        let Some(monitor) = self.window.current_monitor() else {
            return;
        };
        let (monitor_size, origin, window_size) =
            (monitor.size(), monitor.position(), self.window.outer_size());
        self.window.set_outer_position(PhysicalPosition::new(
            origin.x + (monitor_size.width as i32 - window_size.width as i32) / 2,
            origin.y + (monitor_size.height as i32 - window_size.height as i32) / 2,
        ));
    }
}

/// Maps a cursor shape to winit's cursor icon.
fn cursor_icon(shape: CursorShape) -> CursorIcon {
    match shape {
        CursorShape::Arrow => CursorIcon::Default,
        CursorShape::TextInput => CursorIcon::Text,
        CursorShape::ResizeAll => CursorIcon::Move,
        CursorShape::ResizeVertical => CursorIcon::NsResize,
        CursorShape::ResizeHorizontal => CursorIcon::EwResize,
        CursorShape::ResizeDiagonalUp => CursorIcon::NeswResize,
        CursorShape::ResizeDiagonalDown => CursorIcon::NwseResize,
        CursorShape::Hand => CursorIcon::Pointer,
        CursorShape::NotAllowed => CursorIcon::NotAllowed,
    }
}

impl HasWindowHandle for Window {
    /// Delegates to the winit window.
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}

impl HasDisplayHandle for Window {
    /// Delegates to the winit window.
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.window.display_handle()
    }
}

/// Widens a native window id, which is 32 bits wide on some platforms and 64 on
/// others.
fn widen(id: impl Into<u64>) -> u64 {
    id.into()
}
