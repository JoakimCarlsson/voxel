//! The winit application the pump drives: it creates the window on the first
//! resume and turns winit's events into [`Event`]s on the shared queue.

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::error::OsError;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, Ime, KeyEvent, MouseButton as WinitButton,
    MouseScrollDelta, WindowEvent as WinitEvent,
};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, PhysicalKey as WinitPhysicalKey};
use winit::window::{Fullscreen, WindowAttributes, WindowId, WindowLevel};

use crate::config::{WindowDescriptor, WindowMode};
use crate::event::{Event, EventKind, Modifiers, MouseButton};
use crate::key::PhysicalKey;
use crate::platform;
use crate::window::{Shared, Window};

/// How many pixels of touchpad scroll make one line of wheel scroll.
const PIXELS_PER_LINE: f32 = 20.0;

/// Builds the attributes a descriptor asks for. A parent window is passed only
/// where the windowing system is X11, because only there is it a child window.
fn window_attributes(descriptor: &WindowDescriptor, x11: bool) -> WindowAttributes {
    let mut attributes = WindowAttributes::default()
        .with_title(descriptor.title.clone())
        .with_inner_size(LogicalSize::new(descriptor.width, descriptor.height))
        .with_resizable(descriptor.resizable)
        .with_decorations(!descriptor.borderless && descriptor.embed_parent == 0)
        .with_maximized(descriptor.mode == WindowMode::Maximized);
    if descriptor.mode == WindowMode::Fullscreen {
        attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    if descriptor.always_on_top {
        attributes = attributes.with_window_level(WindowLevel::AlwaysOnTop);
    }
    platform::with_embed_parent(attributes, descriptor.embed_parent, x11)
}

/// The modifier bits of winit's modifier state.
fn modifier_bits(state: ModifiersState) -> Modifiers {
    let mut bits = 0;
    if state.shift_key() {
        bits |= Modifiers::SHIFT;
    }
    if state.control_key() {
        bits |= Modifiers::CONTROL;
    }
    if state.alt_key() {
        bits |= Modifiers::ALT;
    }
    if state.super_key() {
        bits |= Modifiers::SUPER;
    }
    Modifiers(bits)
}

/// The mouse button of a winit button, or `None` for one the engine ignores.
fn mouse_button(button: WinitButton) -> Option<MouseButton> {
    match button {
        WinitButton::Left => Some(MouseButton::Left),
        WinitButton::Middle => Some(MouseButton::Middle),
        WinitButton::Right => Some(MouseButton::Right),
        WinitButton::Back => Some(MouseButton::Back),
        WinitButton::Forward => Some(MouseButton::Forward),
        WinitButton::Other(_) => None,
    }
}

/// The Unicode scalar a logical key types, or zero.
fn key_character(event: &KeyEvent) -> u32 {
    match &event.logical_key {
        Key::Character(text) => text.chars().next().map_or(0, u32::from),
        _ => 0,
    }
}

/// The text a pressed key types, without control characters; empty for none.
fn typed_text(event: &KeyEvent, modifiers: Modifiers) -> String {
    if event.state != ElementState::Pressed
        || modifiers.contains(Modifiers::CONTROL)
        || modifiers.contains(Modifiers::SUPER)
    {
        return String::new();
    }
    event
        .text
        .as_ref()
        .map(|text| text.chars().filter(|c| !c.is_control()).collect())
        .unwrap_or_default()
}

/// The application the event loop runs.
pub(crate) struct App {
    /// How to create the window once the loop is running.
    descriptor: WindowDescriptor,
    /// The queue and flags shared with the window.
    shared: Arc<Shared>,
    /// The window, once created.
    window: Option<Arc<Window>>,
    /// The creation failure to report after the loop has run.
    error: Option<OsError>,
    /// The last pointer position in logical pixels, while the pointer is inside.
    pointer: Option<(f32, f32)>,
    /// The modifiers held.
    modifiers: Modifiers,
    /// Whether the window was last known to be minimized.
    minimized: bool,
}

impl App {
    /// Makes an application that creates a window for a descriptor on first resume.
    pub(crate) fn new(descriptor: WindowDescriptor, shared: Arc<Shared>) -> Self {
        Self {
            descriptor,
            shared,
            window: None,
            error: None,
            pointer: None,
            modifiers: Modifiers::default(),
            minimized: false,
        }
    }

    /// The window, once created.
    pub(crate) fn window(&self) -> Option<Arc<Window>> {
        self.window.clone()
    }

    /// Takes the window creation failure, if there was one.
    pub(crate) fn take_error(&mut self) -> Option<OsError> {
        self.error.take()
    }

    /// Queues an event with the modifiers held now.
    fn push(&self, mut event: Event) {
        event.modifiers = self.modifiers;
        self.shared.push(event);
    }

    /// An event of a kind carrying the pointer position.
    fn at_pointer(&self, kind: EventKind) -> Event {
        let (x, y) = self.pointer.unwrap_or_default();
        Event {
            x,
            y,
            ..Event::of(kind)
        }
    }

    /// Queues a minimize or restore event when the window's state changed.
    fn track_minimized(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        let minimized = window.is_minimized();
        if minimized == self.minimized {
            return;
        }
        self.minimized = minimized;
        let kind = if minimized {
            EventKind::Minimized
        } else {
            EventKind::Restored
        };
        self.push(Event::of(kind));
    }

    /// Queues a resize event with the window's pixel size.
    fn push_resized(&self, kind: EventKind) {
        let (width, height) = self
            .window
            .as_ref()
            .map_or((0, 0), |window| window.pixel_size());
        self.push(Event {
            width,
            height,
            ..Event::of(kind)
        });
    }

    /// Queues the pointer movement a cursor report implies.
    fn pointer_moved(&mut self, x: f64, y: f64) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor());
        let position = (x as f32 / scale, y as f32 / scale);
        let (dx, dy) = self.pointer.map_or((0.0, 0.0), |last| {
            (position.0 - last.0, position.1 - last.1)
        });
        self.pointer = Some(position);
        if self.shared.captured() {
            return;
        }
        self.push(Event {
            x: position.0,
            y: position.1,
            dx,
            dy,
            ..Event::of(EventKind::PointerMoved)
        });
    }

    /// Queues the events a keyboard report implies.
    fn key_input(&self, event: &KeyEvent) {
        let WinitPhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        self.push(Event {
            key: PhysicalKey::from_winit(code),
            character: key_character(event),
            pressed: event.state == ElementState::Pressed,
            repeat: event.repeat,
            ..Event::of(EventKind::Key)
        });
        let text = typed_text(event, self.modifiers);
        if !text.is_empty() {
            self.push(Event {
                text,
                ..Event::of(EventKind::Text)
            });
        }
    }

    /// Queues the wheel scroll a report implies.
    fn wheel(&self, delta: MouseScrollDelta) {
        let (dx, dy) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x, y),
            MouseScrollDelta::PixelDelta(position) => (
                position.x as f32 / PIXELS_PER_LINE,
                position.y as f32 / PIXELS_PER_LINE,
            ),
        };
        self.push(Event {
            dx,
            dy,
            ..self.at_pointer(EventKind::MouseWheel)
        });
    }
}

impl ApplicationHandler for App {
    /// Creates the window on first resume.
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = window_attributes(&self.descriptor, platform::is_x11(event_loop));
        match event_loop.create_window(attributes) {
            Ok(window) => {
                platform::adopt_owner(&window, self.descriptor.embed_parent);
                self.window = Some(Arc::new(Window::new(window, self.shared.clone())));
            }
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    /// Turns a winit window event into engine events.
    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: WindowId, event: WinitEvent) {
        match event {
            WinitEvent::CloseRequested => self.push(Event::of(EventKind::CloseRequested)),
            WinitEvent::Resized(_) => {
                self.push_resized(EventKind::Resized);
                self.track_minimized();
            }
            WinitEvent::ScaleFactorChanged { .. } => {
                self.push_resized(EventKind::ScaleChanged);
                self.track_minimized();
            }
            WinitEvent::Focused(focused) => {
                let kind = if focused {
                    EventKind::FocusGained
                } else {
                    EventKind::FocusLost
                };
                if let Some(window) = &self.window {
                    window.follow_focus(focused);
                }
                self.push(Event::of(kind));
                self.track_minimized();
            }
            WinitEvent::Occluded(occluded) => {
                let kind = if occluded {
                    EventKind::Occluded
                } else {
                    EventKind::Exposed
                };
                self.push(Event::of(kind));
                self.track_minimized();
            }
            WinitEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifier_bits(modifiers.state());
            }
            WinitEvent::KeyboardInput { event, .. } => self.key_input(&event),
            WinitEvent::Ime(Ime::Commit(text)) => self.push(Event {
                text,
                ..Event::of(EventKind::Text)
            }),
            WinitEvent::CursorMoved { position, .. } => self.pointer_moved(position.x, position.y),
            WinitEvent::CursorEntered { .. } => self.push(Event::of(EventKind::PointerEntered)),
            WinitEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.push(Event::of(EventKind::PointerLeft));
            }
            WinitEvent::MouseWheel { delta, .. } => self.wheel(delta),
            WinitEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed
                    && self.descriptor.embed_parent != 0
                    && let Some(window) = &self.window
                    && !window.is_focused()
                {
                    window.claim_input_focus();
                }
                if let Some(button) = mouse_button(button) {
                    self.push(Event {
                        button,
                        pressed: state == ElementState::Pressed,
                        ..self.at_pointer(EventKind::MouseButton)
                    });
                }
            }
            WinitEvent::DroppedFile(path) => self.push(Event {
                text: path.to_string_lossy().into_owned(),
                ..self.at_pointer(EventKind::FileDropped)
            }),
            _ => {}
        }
    }

    /// Reports raw pointer motion while the cursor is captured, because the
    /// pointer position no longer moves then.
    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        let DeviceEvent::MouseMotion { delta: (dx, dy) } = event else {
            return;
        };
        if !self.shared.captured() || !self.window.as_ref().is_some_and(|w| w.is_focused()) {
            return;
        }
        self.push(Event {
            dx: dx as f32,
            dy: dy as f32,
            ..self.at_pointer(EventKind::PointerMoved)
        });
    }
}
