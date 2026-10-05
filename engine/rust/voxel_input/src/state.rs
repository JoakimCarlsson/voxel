//! Device state, action strengths and press and release edges.

use std::collections::HashMap;

use crate::map::{BindingKind, Map, valid_strength};

/// The tick of an edge that has not happened.
const NO_TICK: u64 = u64::MAX;

/// Why an action could not be pressed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionError {
    /// The map has no such action.
    UnknownAction,
    /// The strength is not finite or outside 0 to 1.
    InvalidStrength,
}

/// The strength of one action and when it last changed.
#[derive(Clone, Copy, Debug)]
struct ActionState {
    /// Strongest of the pressed bindings and the injected strength.
    strength: f32,
    /// Strength set programmatically.
    injected_strength: f32,
    /// Frame tick of the last press.
    pressed_frame: u64,
    /// Fixed step tick of the last press.
    pressed_step: u64,
    /// Frame tick of the last release.
    released_frame: u64,
    /// Fixed step tick of the last release.
    released_step: u64,
}

impl Default for ActionState {
    fn default() -> Self {
        Self {
            strength: 0.0,
            injected_strength: 0.0,
            pressed_frame: NO_TICK,
            pressed_step: NO_TICK,
            released_frame: NO_TICK,
            released_step: NO_TICK,
        }
    }
}

/// Per-frame and per-fixed-step input state, queried by action name or device.
#[derive(Debug)]
pub struct State {
    /// Strength and edges of each action seen.
    actions: HashMap<String, ActionState>,
    /// Held keys.
    keys: Vec<bool>,
    /// Held mouse buttons.
    mouse_buttons: Vec<bool>,
    /// Cursor position in viewport pixels.
    mouse_position: [f32; 2],
    /// Viewport size in pixels.
    viewport_size: [f32; 2],
    /// Cursor movement this frame.
    mouse_delta: [f32; 2],
    /// Wheel scroll this frame.
    mouse_wheel: [f32; 2],
    /// The requested mouse mode, as the caller codes it.
    mouse_mode: u8,
    /// Frames begun.
    frame_tick: u64,
    /// Fixed steps ended.
    step_tick: u64,
    /// Whether a fixed step is running.
    in_fixed_step: bool,
}

impl State {
    /// Creates the state of a map, with nothing held.
    pub fn new(map: &Map) -> Self {
        let mut state = Self {
            actions: HashMap::new(),
            keys: vec![false; map.key_count()],
            mouse_buttons: vec![false; map.button_count()],
            mouse_position: [0.0; 2],
            viewport_size: [0.0; 2],
            mouse_delta: [0.0; 2],
            mouse_wheel: [0.0; 2],
            mouse_mode: 0,
            frame_tick: 0,
            step_tick: 0,
            in_fixed_step: false,
        };
        state.refresh_actions(map);
        state
    }

    /// Whether an action has nonzero strength.
    pub fn is_action_pressed(&self, action: &str) -> bool {
        self.action_strength(action) > 0.0
    }

    /// Whether an action became pressed this frame, or this fixed step inside
    /// one.
    pub fn is_action_just_pressed(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|state| {
            if self.in_fixed_step {
                state.pressed_step == self.step_tick
            } else {
                state.pressed_frame == self.frame_tick
            }
        })
    }

    /// Whether an action was released this frame, or this fixed step inside
    /// one.
    pub fn is_action_just_released(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|state| {
            if self.in_fixed_step {
                state.released_step == self.step_tick
            } else {
                state.released_frame == self.frame_tick
            }
        })
    }

    /// The strength of an action, 0 if unknown.
    pub fn action_strength(&self, action: &str) -> f32 {
        self.actions.get(action).map_or(0.0, |state| state.strength)
    }

    /// Whether a key is held.
    pub fn is_key_pressed(&self, key: usize) -> bool {
        self.keys.get(key).copied().unwrap_or(false)
    }

    /// Whether a mouse button is held.
    pub fn is_mouse_button_pressed(&self, button: usize) -> bool {
        self.mouse_buttons.get(button).copied().unwrap_or(false)
    }

    /// The cursor position in viewport pixels.
    pub const fn mouse_position(&self) -> [f32; 2] {
        self.mouse_position
    }

    /// The cursor position in normalized device coordinates with y up, or zero
    /// if the viewport is empty.
    pub fn mouse_position_ndc(&self) -> [f32; 2] {
        let [width, height] = self.viewport_size;
        if width.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
            || height.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        {
            return [0.0; 2];
        }
        [
            2.0 * self.mouse_position[0] / width - 1.0,
            1.0 - 2.0 * self.mouse_position[1] / height,
        ]
    }

    /// The cursor movement accumulated this frame.
    pub const fn mouse_delta(&self) -> [f32; 2] {
        self.mouse_delta
    }

    /// The wheel scroll accumulated this frame.
    pub const fn mouse_wheel(&self) -> [f32; 2] {
        self.mouse_wheel
    }

    /// The requested mouse mode.
    pub const fn mouse_mode(&self) -> u8 {
        self.mouse_mode
    }

    /// Presses an action programmatically.
    pub fn action_press(
        &mut self,
        map: &Map,
        action: &str,
        strength: f32,
    ) -> Result<(), ActionError> {
        if !map.has_action(action) {
            return Err(ActionError::UnknownAction);
        }
        if !valid_strength(strength) {
            return Err(ActionError::InvalidStrength);
        }
        self.actions
            .entry(action.to_owned())
            .or_default()
            .injected_strength = strength;
        self.refresh_actions(map);
        Ok(())
    }

    /// Clears an action's injected strength.
    pub fn action_release(&mut self, map: &Map, action: &str) {
        if let Some(entry) = self.actions.get_mut(action) {
            entry.injected_strength = 0.0;
            self.refresh_actions(map);
        }
    }

    /// Sets the requested mouse mode.
    pub const fn set_mouse_mode(&mut self, mode: u8) {
        self.mouse_mode = mode;
    }

    /// Starts a frame, advancing the frame tick and clearing mouse delta and
    /// wheel.
    pub const fn begin_frame(&mut self) {
        self.frame_tick += 1;
        self.mouse_delta = [0.0; 2];
        self.mouse_wheel = [0.0; 2];
    }

    /// Marks the start of a fixed step.
    pub const fn begin_step(&mut self) {
        self.in_fixed_step = true;
    }

    /// Marks the end of a fixed step and advances the step tick.
    pub const fn end_step(&mut self) {
        self.in_fixed_step = false;
        self.step_tick += 1;
    }

    /// Records a key state change and refreshes actions.
    pub fn set_key(&mut self, map: &Map, key: usize, pressed: bool) {
        if let Some(slot) = self.keys.get_mut(key) {
            *slot = pressed;
            self.refresh_actions(map);
        }
    }

    /// Records a mouse button state change and refreshes actions.
    pub fn set_mouse_button(&mut self, map: &Map, button: usize, pressed: bool) {
        if let Some(slot) = self.mouse_buttons.get_mut(button) {
            *slot = pressed;
            self.refresh_actions(map);
        }
    }

    /// Records the cursor position.
    pub const fn set_mouse_position(&mut self, position: [f32; 2]) {
        self.mouse_position = position;
    }

    /// Records the viewport size used for normalized coordinates.
    pub const fn set_viewport_size(&mut self, size: [f32; 2]) {
        self.viewport_size = size;
    }

    /// Accumulates cursor movement for this frame.
    pub fn add_mouse_delta(&mut self, delta: [f32; 2]) {
        self.mouse_delta[0] += delta[0];
        self.mouse_delta[1] += delta[1];
    }

    /// Accumulates wheel scroll for this frame.
    pub fn add_wheel(&mut self, delta: [f32; 2]) {
        self.mouse_wheel[0] += delta[0];
        self.mouse_wheel[1] += delta[1];
    }

    /// Marks every key as released and refreshes actions.
    pub fn release_keys(&mut self, map: &Map) {
        self.keys.fill(false);
        self.refresh_actions(map);
    }

    /// Marks every mouse button as released and refreshes actions.
    pub fn release_mouse_buttons(&mut self, map: &Map) {
        self.mouse_buttons.fill(false);
        self.refresh_actions(map);
    }

    /// Releases all keys and mouse buttons.
    pub fn release_all(&mut self, map: &Map) {
        self.release_keys(map);
        self.release_mouse_buttons(map);
    }

    /// Recomputes each action's strength and records press and release ticks.
    fn refresh_actions(&mut self, map: &Map) {
        for (name, bindings) in map.actions() {
            let state = self.actions.entry(name.clone()).or_default();
            let mut strength = state.injected_strength;
            for binding in bindings {
                let held = match binding.kind {
                    BindingKind::Key => self.keys.get(usize::from(binding.code)),
                    BindingKind::MouseButton => self.mouse_buttons.get(usize::from(binding.code)),
                };
                if held.copied().unwrap_or(false) {
                    strength = strength.max(binding.strength);
                }
            }
            if state.strength == 0.0 && strength > 0.0 {
                state.pressed_frame = self.frame_tick;
                state.pressed_step = self.step_tick;
            } else if state.strength > 0.0 && strength == 0.0 {
                state.released_frame = self.frame_tick;
                state.released_step = self.step_tick;
            }
            state.strength = strength;
        }
    }
}
