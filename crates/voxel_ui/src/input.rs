//! What each kind of control does with an event it is handed.

use voxel_math::select_max;
use voxel_slot::Handle;

use crate::event::{Event, EventKind, MOUSE_LEFT, NoteKind, key};
use crate::geometry::{Rect, Vec2};
use crate::kind::Kind;
use crate::world::World;

impl World {
    /// Whether a point in a control's own space is inside it.
    pub fn has_point(&self, node: Handle, local: Vec2) -> bool {
        self.control(node).is_some_and(|control| {
            local.x >= 0.0 && local.y >= 0.0 && local.x < control.size.x && local.y < control.size.y
        })
    }

    /// Lets a control handle an event whose `local` position is in its own
    /// space; true when it consumed it.
    pub fn gui_input(&mut self, node: Handle, event: &Event) -> bool {
        let Some(control) = self.control(node) else {
            return false;
        };
        match &control.kind {
            Kind::Button(_) | Kind::CheckBox(_) => self.button_input(node, event),
            Kind::Slider(_) => self.slider_input(node, event),
            Kind::ScrollBar(_) => self.scroll_bar_input(node, event),
            Kind::Scroll(_) => self.scroll_input(node, event),
            Kind::Tabs(_) => self.tabs_input(node, event),
            Kind::PopupMenu(_) => self.menu_input(node, event),
            Kind::LineEdit(_) => self.line_edit_input(node, event),
            _ => false,
        }
    }

    /// A button or check box.
    fn button_input(&mut self, node: Handle, event: &Event) -> bool {
        let Some(base) = self
            .control(node)
            .and_then(|control| control.kind.button())
            .cloned()
        else {
            return false;
        };
        if base.disabled {
            return event.kind() == EventKind::MouseButton;
        }
        match event.kind() {
            EventKind::MouseButton => {
                if event.button != MOUSE_LEFT {
                    return false;
                }
                if event.pressed {
                    self.set_held(node, true);
                    self.grab_focus(node);
                    return true;
                }
                let inside = self.has_point(node, event.local);
                self.set_held(node, false);
                if inside {
                    self.button_emit(node);
                }
                true
            }
            EventKind::Key => {
                if !self.has_focus(node) {
                    return false;
                }
                if event.key != key::SPACE && event.key != key::ENTER {
                    return false;
                }
                if event.pressed {
                    self.set_held(node, true);
                } else {
                    self.set_held(node, false);
                    self.button_emit(node);
                }
                true
            }
            _ => false,
        }
    }

    /// Sets whether a button is held down.
    pub fn set_held(&mut self, node: Handle, held: bool) {
        if let Some(base) = self
            .control_mut(node)
            .and_then(|control| control.kind.button_mut())
        {
            base.held = held;
        }
    }

    /// Sets a slider's value from a position along it.
    fn slider_set_from_position(&mut self, node: Handle, local: Vec2) {
        let Some(control) = self.control(node) else {
            return;
        };
        let Kind::Slider(data) = &control.kind else {
            return;
        };
        let size = control.size;
        let vertical = data.vertical;
        let grabber = self.theme_constant(node, "grabber_size");
        if vertical {
            let travel = select_max(size.y - grabber, 1.0);
            let position = voxel_math::select_clamp(local.y - grabber * 0.5, 0.0, travel);
            self.range_set_ratio(node, 1.0 - f64::from(position / travel));
            return;
        }
        let travel = select_max(size.x - grabber, 1.0);
        let position = voxel_math::select_clamp(local.x - grabber * 0.5, 0.0, travel);
        self.range_set_ratio(node, f64::from(position / travel));
    }

    /// A slider.
    fn slider_input(&mut self, node: Handle, event: &Event) -> bool {
        let Some(Kind::Slider(data)) = self.control(node).map(|control| &control.kind) else {
            return false;
        };
        let vertical = data.vertical;
        let grabbing = data.grabbing;
        let step = data.range.step;
        let value = data.range.value;
        let amount = if step > 0.0 { step } else { 1.0 };
        match event.kind() {
            EventKind::MouseButton => {
                if event.button != MOUSE_LEFT {
                    return false;
                }
                if event.pressed {
                    self.set_grabbing(node, true);
                    self.grab_focus(node);
                    self.slider_set_from_position(node, event.local);
                } else {
                    self.set_grabbing(node, false);
                }
                true
            }
            EventKind::MouseMotion => {
                if !grabbing {
                    return false;
                }
                self.slider_set_from_position(node, event.local);
                true
            }
            EventKind::MouseWheel => {
                self.range_set_value(node, value + f64::from(event.wheel.y) * amount);
                true
            }
            EventKind::Key => {
                if !event.pressed {
                    return false;
                }
                let decrease = if vertical {
                    event.key == key::DOWN
                } else {
                    event.key == key::LEFT
                };
                let increase = if vertical {
                    event.key == key::UP
                } else {
                    event.key == key::RIGHT
                };
                if decrease {
                    self.range_set_value(node, value - amount);
                    return true;
                }
                if increase {
                    self.range_set_value(node, value + amount);
                    return true;
                }
                false
            }
            EventKind::Text => false,
        }
    }

    /// Sets whether a slider or scroll bar is being dragged.
    fn set_grabbing(&mut self, node: Handle, grabbing: bool) {
        match self.control_mut(node).map(|control| &mut control.kind) {
            Some(Kind::Slider(data)) => data.grabbing = grabbing,
            Some(Kind::ScrollBar(data)) => data.grabbing = grabbing,
            _ => {}
        }
    }

    /// Sets a scroll bar's value from a position along it.
    fn scroll_bar_set_from_position(&mut self, node: Handle, local: Vec2) {
        let grabber = self.scroll_bar_grabber_rect(node);
        let Some(control) = self.control(node) else {
            return;
        };
        let Kind::ScrollBar(data) = &control.kind else {
            return;
        };
        let vertical = data.vertical;
        let grab_offset = data.grab_offset;
        let extent = if vertical {
            control.size.y
        } else {
            control.size.x
        };
        let length = if vertical {
            grabber.size.y
        } else {
            grabber.size.x
        };
        let travel = select_max(extent - length, 1.0);
        let cursor = if vertical { local.y } else { local.x };
        self.range_set_ratio(
            node,
            f64::from(voxel_math::select_clamp(
                (cursor - grab_offset) / travel,
                0.0,
                1.0,
            )),
        );
    }

    /// A scroll bar.
    fn scroll_bar_input(&mut self, node: Handle, event: &Event) -> bool {
        let Some(Kind::ScrollBar(data)) = self.control(node).map(|control| &control.kind) else {
            return false;
        };
        let vertical = data.vertical;
        let grabbing = data.grabbing;
        match event.kind() {
            EventKind::MouseButton => {
                if event.button != MOUSE_LEFT {
                    return false;
                }
                if !event.pressed {
                    self.set_grabbing(node, false);
                    return true;
                }
                let grabber = self.scroll_bar_grabber_rect(node);
                let grab_offset = if grabber.contains(event.local) {
                    if vertical {
                        event.local.y - grabber.position.y
                    } else {
                        event.local.x - grabber.position.x
                    }
                } else {
                    let offset = if vertical {
                        grabber.size.y * 0.5
                    } else {
                        grabber.size.x * 0.5
                    };
                    self.set_grab_offset(node, offset);
                    self.scroll_bar_set_from_position(node, event.local);
                    offset
                };
                self.set_grab_offset(node, grab_offset);
                self.set_grabbing(node, true);
                true
            }
            EventKind::MouseMotion => {
                if !grabbing {
                    return false;
                }
                self.scroll_bar_set_from_position(node, event.local);
                true
            }
            _ => false,
        }
    }

    /// Sets how far into a scroll bar's grabber a press was.
    fn set_grab_offset(&mut self, node: Handle, offset: f32) {
        if let Some(Kind::ScrollBar(data)) = self.control_mut(node).map(|control| &mut control.kind)
        {
            data.grab_offset = offset;
        }
    }

    /// Whether a scroll container's bar is visible.
    fn bar_visible(&self, bar: Option<Handle>) -> bool {
        bar.and_then(|bar| self.control(bar))
            .is_some_and(|control| control.visible)
    }

    /// A scroll container: the wheel scrolls it.
    fn scroll_input(&mut self, node: Handle, event: &Event) -> bool {
        if event.kind() != EventKind::MouseWheel {
            return false;
        }
        let Some(Kind::Scroll(data)) = self.control(node).map(|control| &control.kind) else {
            return false;
        };
        let (Some(horizontal), Some(vertical)) = (data.horizontal_bar, data.vertical_bar) else {
            return false;
        };
        let step = select_max(self.theme_constant(node, "wheel_step"), 1.0);
        let mut handled = false;
        if self.bar_visible(Some(vertical)) && event.wheel.y != 0.0 {
            let value = self.range_of(vertical).map_or(0.0, |range| range.value);
            self.range_set_value(vertical, value - f64::from(event.wheel.y * step));
            handled = true;
        }
        if self.bar_visible(Some(horizontal)) && event.wheel.x != 0.0 {
            let value = self.range_of(horizontal).map_or(0.0, |range| range.value);
            self.range_set_value(horizontal, value - f64::from(event.wheel.x * step));
            handled = true;
        }
        if handled {
            self.queue_layout(node);
        }
        handled
    }

    /// A tab container: a click on a tab shows it.
    fn tabs_input(&mut self, node: Handle, event: &Event) -> bool {
        if event.kind() != EventKind::MouseButton || !event.pressed || event.button != MOUSE_LEFT {
            return false;
        }
        let tabs: Vec<Rect> = self.tab_rects(node);
        for (index, tab) in tabs.iter().enumerate() {
            if tab.contains(event.local) {
                self.set_current_tab(node, index);
                return true;
            }
        }
        false
    }

    /// The menu row under a position of a menu's own space.
    fn menu_item_at(&self, node: Handle, local: Vec2) -> Option<usize> {
        let control = self.control(node)?;
        let Kind::PopupMenu(data) = &control.kind else {
            return None;
        };
        let content = self
            .theme_stylebox(node, "panel")
            .content_rect(Rect::new(Vec2::default(), control.size));
        let mut y = content.position.y;
        for (index, item) in data.items.iter().enumerate() {
            let height = self.menu_item_height(node, item.separator);
            if local.y >= y && local.y < y + height {
                return if item.separator { None } else { Some(index) };
            }
            y += height;
        }
        None
    }

    /// A popup menu.
    fn menu_input(&mut self, node: Handle, event: &Event) -> bool {
        match event.kind() {
            EventKind::MouseMotion => {
                let hovered = self.menu_item_at(node, event.local);
                if let Some(Kind::PopupMenu(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.hovered = hovered;
                }
                true
            }
            EventKind::MouseButton => {
                if event.button != MOUSE_LEFT {
                    return false;
                }
                if event.pressed {
                    return true;
                }
                let Some(index) = self.menu_item_at(node, event.local) else {
                    return true;
                };
                let Some(Kind::PopupMenu(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                else {
                    return true;
                };
                let Some(item) = data.items.get_mut(index) else {
                    return true;
                };
                if item.disabled {
                    return true;
                }
                if item.checkable {
                    item.checked = !item.checked;
                }
                self.note(node, NoteKind::ItemSelected, 0.0, index as u64, Vec::new());
                self.close_popup_of(node);
                true
            }
            _ => false,
        }
    }

    /// Closes a popup in the interface it belongs to.
    pub fn close_popup_of(&mut self, node: Handle) {
        if let Some(ui) = self.ui_of(node) {
            self.close_popup(ui, node);
        }
    }

    /// Inserts typed text at the caret of an edit.
    fn line_edit_insert(
        &mut self,
        node: Handle,
        data: &mut crate::kind::LineEditData,
        value: &[u8],
    ) {
        if !data.editable {
            return;
        }
        data.erase_selection();
        let mut value = value;
        if data.max_length > 0 && data.text.len() + value.len() > data.max_length {
            let room = data.max_length - data.max_length.min(data.text.len());
            if room == 0 {
                return;
            }
            value = value.get(..room).unwrap_or(value);
        }
        let caret = data.caret.min(data.text.len());
        data.text.splice(caret..caret, value.iter().copied());
        data.caret += value.len();
        data.deselect();
        self.line_edit_changed(node, data);
    }

    /// Keeps the caret in view and tells the owner the text changed.
    fn line_edit_changed(&mut self, node: Handle, data: &mut crate::kind::LineEditData) {
        self.update_scroll_of(node, data);
        self.note(node, NoteKind::TextChanged, 0.0, 0, data.text.clone());
    }

    /// A line edit.
    fn line_edit_input(&mut self, node: Handle, event: &Event) -> bool {
        match event.kind() {
            EventKind::MouseButton => {
                if event.button != MOUSE_LEFT {
                    return false;
                }
                if event.pressed {
                    self.grab_focus(node);
                    let Some(mut data) = self.take_line_edit(node) else {
                        return true;
                    };
                    data.caret = self.line_edit_index_at(node, &data, event.local.x);
                    data.selection_anchor = data.caret;
                    data.selecting = true;
                    data.dragging = true;
                    self.update_scroll_of(node, &mut data);
                    self.put_line_edit(node, data);
                } else if let Some(mut data) = self.take_line_edit(node) {
                    data.dragging = false;
                    if data.caret == data.selection_anchor {
                        data.deselect();
                    }
                    self.put_line_edit(node, data);
                }
                true
            }
            EventKind::MouseMotion => {
                let Some(mut data) = self.take_line_edit(node) else {
                    return false;
                };
                if !data.dragging {
                    return false;
                }
                data.caret = self.line_edit_index_at(node, &data, event.local.x);
                self.update_scroll_of(node, &mut data);
                self.put_line_edit(node, data);
                true
            }
            EventKind::Text => {
                let Some(mut data) = self.take_line_edit(node) else {
                    return false;
                };
                if !data.editable || !self.has_focus(node) {
                    return false;
                }
                self.line_edit_insert(node, &mut data, &event.text);
                self.put_line_edit(node, data);
                true
            }
            EventKind::Key => {
                if !event.pressed || !self.has_focus(node) {
                    return false;
                }
                self.line_edit_key(node, event)
            }
            EventKind::MouseWheel => false,
        }
    }

    /// A key pressed in a focused line edit.
    fn line_edit_key(&mut self, node: Handle, event: &Event) -> bool {
        let Some(mut data) = self.take_line_edit(node) else {
            return false;
        };
        let handled = match event.key {
            key::LEFT => {
                let target = data.previous_index(data.caret);
                if event.shift {
                    if !data.selecting {
                        data.selection_anchor = data.caret;
                        data.selecting = true;
                    }
                    data.caret = target;
                } else {
                    data.caret = if data.has_selection() {
                        data.selection_begin()
                    } else {
                        target
                    };
                    data.deselect();
                }
                self.update_scroll_of(node, &mut data);
                true
            }
            key::RIGHT => {
                let target = data.next_index(data.caret);
                if event.shift {
                    if !data.selecting {
                        data.selection_anchor = data.caret;
                        data.selecting = true;
                    }
                    data.caret = target;
                } else {
                    data.caret = if data.has_selection() {
                        data.selection_end()
                    } else {
                        target
                    };
                    data.deselect();
                }
                self.update_scroll_of(node, &mut data);
                true
            }
            key::HOME => {
                data.caret = 0;
                if !event.shift {
                    data.deselect();
                }
                self.update_scroll_of(node, &mut data);
                true
            }
            key::END => {
                data.caret = data.text.len();
                if !event.shift {
                    data.deselect();
                }
                self.update_scroll_of(node, &mut data);
                true
            }
            key::BACKSPACE => {
                if data.editable {
                    if data.has_selection() {
                        data.erase_selection();
                    } else if data.caret > 0 {
                        let target = data.previous_index(data.caret);
                        let end = data.caret.min(data.text.len());
                        data.text.drain(target..end);
                        data.caret = target;
                    }
                    data.deselect();
                    self.line_edit_changed(node, &mut data);
                }
                true
            }
            key::DELETE => {
                if data.editable {
                    if data.has_selection() {
                        data.erase_selection();
                    } else if data.caret < data.text.len() {
                        let target = data.next_index(data.caret);
                        let start = data.caret;
                        data.text.drain(start..target);
                    }
                    data.deselect();
                    self.line_edit_changed(node, &mut data);
                }
                true
            }
            key::A => {
                if event.control {
                    data.select_all();
                    true
                } else {
                    false
                }
            }
            key::ENTER => {
                self.note(node, NoteKind::TextSubmitted, 0.0, 0, data.text.clone());
                true
            }
            key::ESCAPE => {
                self.put_line_edit(node, data);
                self.release_focus(node);
                return true;
            }
            _ => false,
        };
        self.put_line_edit(node, data);
        handled
    }
}
