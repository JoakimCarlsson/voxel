//! The actions and their bindings.

use std::collections::HashMap;

/// What a binding reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingKind {
    /// A keyboard key.
    Key,
    /// A mouse button.
    MouseButton,
}

/// A single key or mouse button contributing strength to an action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding {
    /// What the code names.
    pub kind: BindingKind,
    /// The key or button code.
    pub code: u8,
    /// Strength contributed while held, in `[0, 1]`.
    pub strength: f32,
}

/// Why a binding was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindError {
    /// The action name is empty.
    EmptyAction,
    /// The key is unknown or out of range.
    InvalidKey,
    /// The mouse button is out of range.
    InvalidButton,
    /// The strength is not finite or outside 0 to 1.
    InvalidStrength,
}

/// Whether a strength is finite and within 0 to 1.
pub fn valid_strength(strength: f32) -> bool {
    strength.is_finite() && (0.0..=1.0).contains(&strength)
}

/// Named actions and the physical inputs bound to them.
#[derive(Clone, Debug)]
pub struct Map {
    /// The bindings of each action.
    actions: HashMap<String, Vec<Binding>>,
    /// Number of key codes; code 0 is the unknown key.
    key_count: usize,
    /// Number of mouse button codes.
    button_count: usize,
}

impl Map {
    /// Creates an empty map for `key_count` key codes and `button_count` mouse
    /// button codes.
    pub fn new(key_count: usize, button_count: usize) -> Self {
        Self {
            actions: HashMap::new(),
            key_count,
            button_count,
        }
    }

    /// Registers an action; does nothing if it already exists.
    pub fn add_action(&mut self, action: &str) -> Result<(), BindError> {
        if action.is_empty() {
            return Err(BindError::EmptyAction);
        }
        self.actions.entry(action.to_owned()).or_default();
        Ok(())
    }

    /// Removes an action and all of its bindings.
    pub fn erase_action(&mut self, action: &str) {
        self.actions.remove(action);
    }

    /// Removes every binding of an action but keeps the action.
    pub fn clear_bindings(&mut self, action: &str) {
        if let Some(bindings) = self.actions.get_mut(action) {
            bindings.clear();
        }
    }

    /// Binds a key to an action, creating the action if needed.
    pub fn bind_key(&mut self, action: &str, key: usize, strength: f32) -> Result<(), BindError> {
        if key == 0 || key >= self.key_count {
            return Err(BindError::InvalidKey);
        }
        self.bind(action, BindingKind::Key, key, strength)
    }

    /// Binds a mouse button to an action, creating the action if needed.
    pub fn bind_mouse_button(
        &mut self,
        action: &str,
        button: usize,
        strength: f32,
    ) -> Result<(), BindError> {
        if button >= self.button_count {
            return Err(BindError::InvalidButton);
        }
        self.bind(action, BindingKind::MouseButton, button, strength)
    }

    /// Adds a binding after creating the action; the strength is checked once
    /// the action exists.
    fn bind(
        &mut self,
        action: &str,
        kind: BindingKind,
        code: usize,
        strength: f32,
    ) -> Result<(), BindError> {
        self.add_action(action)?;
        if !valid_strength(strength) {
            return Err(BindError::InvalidStrength);
        }
        if let (Some(bindings), Ok(code)) = (self.actions.get_mut(action), u8::try_from(code)) {
            bindings.push(Binding {
                kind,
                code,
                strength,
            });
        }
        Ok(())
    }

    /// Whether an action is registered.
    pub fn has_action(&self, action: &str) -> bool {
        self.actions.contains_key(action)
    }

    /// Every action and its bindings.
    pub fn actions(&self) -> impl Iterator<Item = (&String, &Vec<Binding>)> {
        self.actions.iter()
    }

    /// Number of key codes.
    pub const fn key_count(&self) -> usize {
        self.key_count
    }

    /// Number of mouse button codes.
    pub const fn button_count(&self) -> usize {
        self.button_count
    }
}
