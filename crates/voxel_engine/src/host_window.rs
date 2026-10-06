//! The window of a run and its event pump.

use std::sync::Arc;
use std::time::Duration;

use voxel_window::{CursorMode, Event, EventPump, Window, WindowDescriptor};

use crate::desktop::MouseMode;
use crate::error::{EngineError, EngineResult};

/// A window and the pump that collects its events. The engine runs on the
/// thread that created it and never hands the pump control.
pub struct WindowHost {
    /// The event loop, pumped once per poll.
    pump: EventPump,
    /// The window.
    window: Arc<Window>,
}

impl WindowHost {
    /// Creates the window a descriptor asks for.
    ///
    /// # Errors
    ///
    /// The reason the window could not be created.
    pub fn create(descriptor: WindowDescriptor) -> EngineResult<Self> {
        let (pump, window) = EventPump::create(descriptor).map_err(|problem| {
            EngineError::new(format!("Could not create the window: {problem}"))
        })?;
        Ok(Self { pump, window })
    }

    /// The window.
    pub const fn window(&self) -> &Arc<Window> {
        &self.window
    }

    /// The next event, pumping the window without waiting when none is queued.
    pub fn poll_event(&mut self) -> Option<Event> {
        self.wait_event(Duration::ZERO)
    }

    /// The next event, waiting up to `timeout` for one when none is queued.
    pub fn wait_event(&mut self, timeout: Duration) -> Option<Event> {
        if let Some(event) = self.pump.next_event() {
            return Some(event);
        }
        self.pump.pump(timeout);
        self.pump.next_event()
    }

    /// The drawable area in pixels.
    pub fn drawable_size(&self) -> (u32, u32) {
        self.window.pixel_size()
    }

    /// The window's size in logical pixels, which pointer positions use.
    pub fn logical_size(&self) -> (u32, u32) {
        let (width, height) = self.window.logical_size();
        (width.round() as u32, height.round() as u32)
    }

    /// Applies a mouse mode to the window.
    pub fn apply_mouse_mode(&self, mode: MouseMode) {
        let cursor = match mode {
            MouseMode::Visible => CursorMode::Visible,
            MouseMode::Captured => CursorMode::Captured,
            MouseMode::Confined => CursorMode::Confined,
        };
        self.window.set_cursor_mode(cursor);
    }

    /// Turns text input on or off.
    pub fn set_text_input(&self, enabled: bool) {
        self.window.set_text_input(enabled);
    }
}
