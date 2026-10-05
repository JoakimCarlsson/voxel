//! The raw pointer and keyboard state the viewport reads: which buttons are
//! held, which presses began over the viewport, the motion since the last
//! frame and the keys pressed.
//!
//! The toolkit routes input to the elements of the interface; the viewport is
//! the hole in it, so the host feeds every event here as well and says whether
//! a press began where the interface let it through.

use voxel_window::{Event, EventKind, Modifiers, MouseButton, PhysicalKey};

/// The buttons the viewport tracks.
const BUTTONS: usize = 3;

/// A key going down, and whether the interface took it first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    /// The key.
    pub key: PhysicalKey,
    /// The modifiers held with it.
    pub modifiers: Modifiers,
    /// Whether a focused element of the interface used it.
    pub consumed: bool,
}

/// The index of a tracked button, none for the side buttons.
const fn slot(button: MouseButton) -> Option<usize> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Back | MouseButton::Forward => None,
    }
}

/// Pointer and keyboard state, accumulated between frames.
#[derive(Clone, Debug, Default)]
pub struct RawInput {
    /// The pointer in logical pixels, none while it is outside the window.
    pointer: Option<[f32; 2]>,
    /// The modifiers held as of the last event.
    modifiers: Modifiers,
    /// Which buttons are down.
    down: [bool; BUTTONS],
    /// Which held presses began over the viewport.
    captured: [bool; BUTTONS],
    /// Which presses over the viewport happened since the last frame.
    pressed: [bool; BUTTONS],
    /// Which captured presses were released since the last frame.
    released: [bool; BUTTONS],
    /// Where each captured press began.
    origin: [[f32; 2]; BUTTONS],
    /// The farthest the pointer got from where each captured press began.
    travel: [f32; BUTTONS],
    /// The pointer motion since the last frame.
    delta: [f32; 2],
    /// The wheel notches since the last frame, positive away from the user.
    wheel: f32,
    /// The keys held.
    keys: Vec<PhysicalKey>,
    /// The key presses since the last frame.
    presses: Vec<KeyPress>,
}

impl RawInput {
    /// Takes in a pointer, button or wheel event. `claim` says a press began
    /// over the viewport where the interface lets it through.
    pub fn observe_pointer(&mut self, event: &Event, claim: bool) {
        self.modifiers = event.modifiers;
        match event.kind {
            EventKind::PointerMoved => {
                let at = [event.x, event.y];
                if self.pointer.is_some() {
                    self.delta[0] += event.dx;
                    self.delta[1] += event.dy;
                }
                self.pointer = Some(at);
                for index in 0..BUTTONS {
                    if self.captured[index] && self.down[index] {
                        let from = self.origin[index];
                        let distance = (at[0] - from[0]).hypot(at[1] - from[1]);
                        self.travel[index] = self.travel[index].max(distance);
                    }
                }
            }
            EventKind::PointerLeft => self.pointer = None,
            EventKind::MouseButton => {
                let Some(index) = slot(event.button) else {
                    return;
                };
                if event.pressed {
                    self.down[index] = true;
                    self.captured[index] = claim;
                    self.pressed[index] = claim;
                    self.origin[index] = [event.x, event.y];
                    self.travel[index] = 0.0;
                } else {
                    self.down[index] = false;
                    self.released[index] = self.captured[index];
                    if !self.captured[index] {
                        self.travel[index] = 0.0;
                    }
                }
            }
            EventKind::MouseWheel => self.wheel += event.dy,
            _ => {}
        }
    }

    /// Takes in a key event; `consumed` says the interface used it.
    pub fn observe_key(&mut self, event: &Event, consumed: bool) {
        self.modifiers = event.modifiers;
        if event.pressed {
            if !self.keys.contains(&event.key) {
                self.keys.push(event.key);
            }
            if !event.repeat {
                self.presses.push(KeyPress {
                    key: event.key,
                    modifiers: event.modifiers,
                    consumed,
                });
            }
        } else {
            self.keys.retain(|key| *key != event.key);
        }
    }

    /// Forgets everything held, as when the window loses focus.
    pub fn release_all(&mut self) {
        self.down = [false; BUTTONS];
        self.captured = [false; BUTTONS];
        self.keys.clear();
    }

    /// Ends a frame: edges, motion and the wheel start again from zero.
    pub fn end_frame(&mut self) {
        self.pressed = [false; BUTTONS];
        for index in 0..BUTTONS {
            if self.released[index] {
                self.captured[index] = false;
            }
        }
        self.released = [false; BUTTONS];
        self.delta = [0.0; 2];
        self.wheel = 0.0;
        self.presses.clear();
    }

    /// The pointer in logical pixels.
    pub const fn pointer(&self) -> Option<[f32; 2]> {
        self.pointer
    }

    /// The modifiers held.
    pub const fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// The pointer motion since the last frame.
    pub const fn delta(&self) -> [f32; 2] {
        self.delta
    }

    /// The wheel notches since the last frame.
    pub const fn wheel(&self) -> f32 {
        self.wheel
    }

    /// Whether a button is down.
    pub fn is_down(&self, button: MouseButton) -> bool {
        slot(button).is_some_and(|index| self.down[index])
    }

    /// Whether a button is down and its press began over the viewport.
    pub fn is_captured(&self, button: MouseButton) -> bool {
        slot(button).is_some_and(|index| self.down[index] && self.captured[index])
    }

    /// Whether a press began over the viewport since the last frame.
    pub fn was_pressed(&self, button: MouseButton) -> bool {
        slot(button).is_some_and(|index| self.pressed[index])
    }

    /// Whether a captured press ended since the last frame.
    pub fn was_released(&self, button: MouseButton) -> bool {
        slot(button).is_some_and(|index| self.released[index])
    }

    /// How far the pointer strayed during the last captured press of a button.
    pub fn travel(&self, button: MouseButton) -> f32 {
        slot(button).map_or(0.0, |index| self.travel[index])
    }

    /// Whether a key is held.
    pub fn key_down(&self, key: PhysicalKey) -> bool {
        self.keys.contains(&key)
    }

    /// Whether a key went down since the last frame.
    pub fn key_pressed(&self, key: PhysicalKey) -> bool {
        self.presses.iter().any(|press| press.key == key)
    }

    /// The key presses since the last frame.
    pub fn key_presses(&self) -> &[KeyPress] {
        &self.presses
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A button event.
    fn button(button: MouseButton, pressed: bool, x: f32, y: f32) -> Event {
        Event {
            button,
            pressed,
            x,
            y,
            ..Event::of(EventKind::MouseButton)
        }
    }

    /// A pointer move.
    fn moved(x: f32, y: f32, dx: f32, dy: f32) -> Event {
        Event {
            x,
            y,
            dx,
            dy,
            ..Event::of(EventKind::PointerMoved)
        }
    }

    /// A press is captured only when claimed, and edges clear each frame.
    #[test]
    fn presses_capture_and_edges_clear() {
        let mut input = RawInput::default();
        input.observe_pointer(&button(MouseButton::Left, true, 5.0, 5.0), false);
        assert!(input.is_down(MouseButton::Left));
        assert!(!input.is_captured(MouseButton::Left));
        input.observe_pointer(&button(MouseButton::Left, false, 5.0, 5.0), false);
        input.end_frame();
        input.observe_pointer(&button(MouseButton::Right, true, 5.0, 5.0), true);
        assert!(input.was_pressed(MouseButton::Right));
        assert!(input.is_captured(MouseButton::Right));
        input.end_frame();
        assert!(!input.was_pressed(MouseButton::Right));
        assert!(input.is_captured(MouseButton::Right));
        input.observe_pointer(&button(MouseButton::Right, false, 5.0, 5.0), true);
        assert!(input.was_released(MouseButton::Right));
        input.end_frame();
        assert!(!input.is_captured(MouseButton::Right));
    }

    /// Travel measures the farthest the pointer got from the press.
    #[test]
    fn travel_tracks_the_drag() {
        let mut input = RawInput::default();
        input.observe_pointer(&moved(0.0, 0.0, 0.0, 0.0), false);
        input.observe_pointer(&button(MouseButton::Left, true, 0.0, 0.0), true);
        input.observe_pointer(&moved(3.0, 4.0, 3.0, 4.0), false);
        input.observe_pointer(&moved(1.0, 0.0, -2.0, -4.0), false);
        assert!((input.travel(MouseButton::Left) - 5.0).abs() < 1e-5);
        assert_eq!(input.delta(), [1.0, 0.0]);
        input.end_frame();
        assert_eq!(input.delta(), [0.0, 0.0]);
    }

    /// Keys stay held until released; repeats are not new presses.
    #[test]
    fn keys_hold_and_press() {
        let mut input = RawInput::default();
        let down = Event {
            key: PhysicalKey::W,
            pressed: true,
            ..Event::of(EventKind::Key)
        };
        input.observe_key(&down, false);
        input.observe_key(
            &Event {
                repeat: true,
                ..down.clone()
            },
            false,
        );
        assert!(input.key_down(PhysicalKey::W));
        assert_eq!(input.key_presses().len(), 1);
        input.end_frame();
        assert!(input.key_down(PhysicalKey::W));
        assert!(!input.key_pressed(PhysicalKey::W));
        input.observe_key(
            &Event {
                pressed: false,
                ..down
            },
            false,
        );
        assert!(!input.key_down(PhysicalKey::W));
    }
}
