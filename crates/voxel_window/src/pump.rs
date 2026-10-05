//! The winit event loop, pumped once per frame by the engine's own loop.

use std::sync::Arc;
use std::time::Duration;

use winit::event_loop::EventLoop;
use winit::platform::pump_events::EventLoopExtPumpEvents;

use crate::app::App;
use crate::config::{WindowDescriptor, WindowError};
use crate::event::Event;
use crate::window::{Shared, Window};

/// How many times the loop is pumped while waiting for the windowing system to
/// ask for the window.
const CREATION_PUMPS: usize = 100;

/// How long each of those pumps waits.
const CREATION_WAIT: Duration = Duration::from_millis(10);

/// The event loop and the events it collected. It belongs to the thread that
/// created it and is never handed control: [`EventPump::pump`] runs it for as
/// long as the caller says and returns.
pub struct EventPump {
    /// The winit loop.
    event_loop: EventLoop<()>,
    /// The application the loop drives.
    app: App,
    /// The queue the application fills.
    shared: Arc<Shared>,
}

impl EventPump {
    /// Creates the event loop and the window it asks for.
    ///
    /// # Errors
    ///
    /// Returns [`WindowError`] when the size is empty, the event loop cannot be
    /// created, or the operating system refuses the window.
    pub fn create(descriptor: WindowDescriptor) -> Result<(Self, Arc<Window>), WindowError> {
        if descriptor.width == 0 || descriptor.height == 0 {
            return Err(WindowError::EmptySize);
        }
        let event_loop = crate::platform::build_event_loop(&descriptor)?;
        let shared = Arc::new(Shared::default());
        let mut pump = Self {
            event_loop,
            app: App::new(descriptor, shared.clone()),
            shared,
        };
        for _ in 0..CREATION_PUMPS {
            pump.pump(CREATION_WAIT);
            if let Some(error) = pump.app.take_error() {
                return Err(WindowError::Window(error));
            }
            if let Some(window) = pump.app.window() {
                return Ok((pump, window));
            }
        }
        Err(WindowError::NeverResumed)
    }

    /// Runs the loop for at most `timeout`, returning early once events have
    /// been handled. A zero timeout never blocks. The events end up in the
    /// queue read by [`EventPump::next_event`].
    pub fn pump(&mut self, timeout: Duration) {
        let _ = self
            .event_loop
            .pump_app_events(Some(timeout), &mut self.app);
    }

    /// Takes the oldest collected event.
    pub fn next_event(&self) -> Option<Event> {
        self.shared.pop()
    }

    /// The payload size in bytes of the oldest collected event, or `None`
    /// without one.
    pub fn peek_payload_len(&self) -> Option<usize> {
        self.shared.peek_payload_len()
    }
}
