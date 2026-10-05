//! The structure of the control tree: parents and children, which interface a
//! control belongs to, and the theme lookup that walks both.

use voxel_slot::Handle;

use crate::geometry::{Color, Vec2};
use crate::theme::{StyleBox, Theme};
use crate::world::World;

/// How many base types a theme lookup follows from one type.
const MAX_TYPE_DEPTH: usize = 8;

/// The font size a lookup answers when no theme has one.
const FALLBACK_FONT_SIZE: f32 = 16.0;

impl World {
    /// Whether `ancestor` is `node` or contains it in its subtree.
    pub fn is_ancestor_of(&self, ancestor: Handle, node: Handle) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.control(id).and_then(|control| control.parent);
        }
        false
    }

    /// The first descendant of a control, depth first, that has a name.
    pub fn find(&self, node: Handle, name: &[u8]) -> Option<Handle> {
        let control = self.control(node)?;
        for child in &control.children {
            let entry = self.control(*child)?;
            if entry.name == name {
                return Some(*child);
            }
            if let Some(found) = self.find(*child, name) {
                return Some(found);
            }
        }
        None
    }

    /// Moves a control, with its subtree, under another parent.
    pub fn reparent(&mut self, node: Handle, parent: Handle) {
        if self.is_ancestor_of(node, parent) {
            return;
        }
        if let Some(old) = self.control(node).and_then(|control| control.parent) {
            self.take_child(old, node);
        }
        self.add_child(parent, node);
    }

    /// Appends a child to a parent, which places it in the parent's interface.
    pub fn add_child(&mut self, parent: Handle, child: Handle) {
        let Some(ui) = self.control(parent).map(|control| control.ui) else {
            return;
        };
        if !self.is_live(child) {
            return;
        }
        if let Some(control) = self.control_mut(parent) {
            control.children.push(child);
        }
        if let Some(control) = self.control_mut(child) {
            control.parent = Some(parent);
        }
        self.propagate_ui(child, ui);
        self.propagate_theme_changed(child);
        self.update_minimum_size(parent);
        self.queue_layout(parent);
    }

    /// Removes a child from a parent, which takes it out of the interface.
    pub fn take_child(&mut self, parent: Handle, child: Handle) -> bool {
        let Some(position) = self
            .control(parent)
            .and_then(|control| control.children.iter().position(|entry| *entry == child))
        else {
            return false;
        };
        if let Some(control) = self.control_mut(parent) {
            control.children.remove(position);
        }
        self.propagate_ui(child, None);
        if let Some(control) = self.control_mut(child) {
            control.parent = None;
        }
        self.update_minimum_size(parent);
        self.queue_layout(parent);
        true
    }

    /// Puts a control and its subtree in an interface, or in none, and makes
    /// the interface forget what it held of the subtree it leaves.
    pub fn propagate_ui(&mut self, node: Handle, ui: Option<Handle>) {
        let Some(control) = self.control(node) else {
            return;
        };
        if control.ui == ui {
            return;
        }
        let previous = control.ui;
        let children = control.children.clone();
        if let Some(previous) = previous {
            self.forget(previous, node);
        }
        if let Some(control) = self.control_mut(node) {
            control.ui = ui;
        }
        for child in children {
            self.propagate_ui(child, ui);
        }
    }

    /// Removes a control and everything under it.
    pub fn destroy_tree(&mut self, node: Handle) {
        let children = self
            .control(node)
            .map(|control| control.children.clone())
            .unwrap_or_default();
        for child in children {
            self.destroy_tree(child);
        }
        self.destroy_control(node);
    }

    /// Removes a control from the tree and from every interface that refers to
    /// it. Its children are left without a parent.
    pub fn destroy_control(&mut self, node: Handle) {
        let Some(control) = self.control(node) else {
            return;
        };
        let parent = control.parent;
        let children = control.children.clone();
        if let Some(ui) = control.ui {
            self.forget(ui, node);
        }
        if let Some(parent) = parent {
            if let Some(control) = self.control_mut(parent) {
                control.children.retain(|entry| *entry != node);
            }
            self.update_minimum_size(parent);
        }
        for child in children {
            if let Some(control) = self.control_mut(child) {
                control.parent = None;
            }
        }
        self.controls.remove(node);
        self.notes.retain(|note| note.node != node);
        self.note_plain(node, crate::event::NoteKind::Destroyed);
    }

    /// The position of a control relative to the root.
    pub fn global_position(&self, node: Handle) -> Vec2 {
        let mut result = Vec2::default();
        let mut current = Some(node);
        let mut first = true;
        while let Some(id) = current {
            let Some(control) = self.control(id) else {
                break;
            };
            result = if first {
                control.position
            } else {
                result + control.position
            };
            first = false;
            current = control.parent;
        }
        result
    }

    /// Whether a control and every ancestor are visible.
    pub fn visible_in_tree(&self, node: Handle) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            let Some(control) = self.control(id) else {
                return false;
            };
            if !control.visible {
                return false;
            }
            current = control.parent;
        }
        true
    }

    /// The colour multiplied into a control: its own modulate times every
    /// ancestor's.
    pub fn effective_modulate(&self, node: Handle) -> Color {
        let Some(control) = self.control(node) else {
            return Color::default();
        };
        let mut result = control.modulate;
        let mut current = control.parent;
        while let Some(id) = current {
            let Some(ancestor) = self.control(id) else {
                break;
            };
            result = result.modulated(ancestor.modulate);
            current = ancestor.parent;
        }
        result
    }

    /// Looks a theme item up for a control: its variation, then its types up
    /// each base chain, in its own theme and its ancestors' before the
    /// interface's.
    fn find_in_themes<T>(
        &self,
        node: Handle,
        name: &str,
        lookup: impl Fn(&Theme, &str, &str) -> Option<T>,
    ) -> Option<T> {
        let control = self.control(node)?;
        let mut types: Vec<&str> = Vec::new();
        if !control.variation.is_empty() {
            types.push(control.variation.as_str());
        }
        types.extend_from_slice(control.kind.theme_types());

        let chain = |theme: &Theme| -> Option<T> {
            for type_name in &types {
                let mut current: &str = type_name;
                for _ in 0..MAX_TYPE_DEPTH {
                    if let Some(found) = lookup(theme, current, name) {
                        return Some(found);
                    }
                    let base = theme.type_base(current);
                    if base.is_empty() {
                        break;
                    }
                    current = base;
                }
            }
            None
        };

        let mut owner = Some(node);
        while let Some(id) = owner {
            let holder = self.control(id)?;
            if let Some(theme) = holder.theme.and_then(|theme| self.themes.get(theme))
                && let Some(found) = chain(theme)
            {
                return Some(found);
            }
            owner = holder.parent;
        }

        let fallback = self
            .ui_of(node)
            .and_then(|ui| self.uis.get(ui))
            .and_then(|ui| ui.theme)
            .and_then(|theme| self.themes.get(theme))?;
        chain(fallback)
    }

    /// A style box by name through overrides, ancestor themes and the
    /// interface theme; an empty box when none has it.
    pub fn theme_stylebox(&self, node: Handle, name: &str) -> StyleBox {
        if let Some(found) = self
            .control(node)
            .and_then(|control| control.overrides.styleboxes.get(name))
        {
            return found.clone();
        }
        self.find_in_themes(node, name, |theme, type_name, item| {
            theme.stylebox(type_name, item).cloned()
        })
        .unwrap_or_default()
    }

    /// A colour by name; white when none has it.
    pub fn theme_color(&self, node: Handle, name: &str) -> Color {
        if let Some(found) = self
            .control(node)
            .and_then(|control| control.overrides.colors.get(name))
        {
            return *found;
        }
        self.find_in_themes(node, name, |theme, type_name, item| {
            theme.color(type_name, item)
        })
        .unwrap_or_default()
    }

    /// A constant by name; zero when none has it.
    pub fn theme_constant(&self, node: Handle, name: &str) -> f32 {
        if let Some(found) = self
            .control(node)
            .and_then(|control| control.overrides.constants.get(name))
        {
            return *found;
        }
        self.find_in_themes(node, name, |theme, type_name, item| {
            theme.constant(type_name, item)
        })
        .unwrap_or(0.0)
    }

    /// A font size by name; sixteen when none has it.
    pub fn theme_font_size(&self, node: Handle, name: &str) -> f32 {
        if let Some(found) = self
            .control(node)
            .and_then(|control| control.overrides.font_sizes.get(name))
        {
            return *found;
        }
        self.find_in_themes(node, name, |theme, type_name, item| {
            theme.font_size(type_name, item)
        })
        .unwrap_or(FALLBACK_FONT_SIZE)
    }

    /// Tells a control and its descendants that theme data may have changed.
    pub fn propagate_theme_changed(&mut self, node: Handle) {
        self.notify_theme_changed(node);
        let children = self
            .control(node)
            .map(|control| control.children.clone())
            .unwrap_or_default();
        for child in children {
            self.propagate_theme_changed(child);
        }
    }

    /// Invalidates the minimum size after theme data may have changed.
    pub fn notify_theme_changed(&mut self, node: Handle) {
        self.update_minimum_size(node);
    }
}
