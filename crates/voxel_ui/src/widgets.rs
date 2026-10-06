//! Changing what widgets hold from code: ranges, buttons, text fields, tabs and
//! menus, with the notifications each change raises.

use voxel_math::select_max;
use voxel_slot::Handle;

use crate::event::NoteKind;
use crate::geometry::{Rect, Vec2};
use crate::kind::{Kind, LineEditData, MenuItem, RangeData};
use crate::world::World;

/// `std::max` for doubles: `a` unless `a < b`.
fn max64(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}

/// `std::clamp` for doubles.
fn clamp64(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// A value limited to a range and rounded to its step.
fn clamp_value(range: &RangeData, value: f64) -> f64 {
    let upper = max64(range.minimum, range.maximum - range.page);
    let mut result = clamp64(value, range.minimum, upper);
    if range.step > 0.0 {
        result = range.minimum + ((result - range.minimum) / range.step).round() * range.step;
        result = clamp64(result, range.minimum, upper);
    }
    result
}

/// How far through its span a range's value is.
pub fn range_ratio(range: &RangeData) -> f64 {
    let span = range.maximum - range.page - range.minimum;
    if span <= 0.0 {
        return 0.0;
    }
    clamp64((range.value - range.minimum) / span, 0.0, 1.0)
}

/// Whether a byte continues a UTF-8 sequence.
fn is_continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// How many characters are shown before byte `index`: one per code point when
/// `secret` masks the text, otherwise the clamped byte index.
pub fn displayed_length(text: &[u8], index: usize, secret: bool) -> usize {
    let limit = index.min(text.len());
    if !secret {
        return limit;
    }
    text.iter()
        .take(limit)
        .filter(|byte| !is_continuation(**byte))
        .count()
}

impl LineEditData {
    /// The text as it is shown: masked when secret.
    pub fn displayed(&self) -> Vec<u8> {
        if !self.secret {
            return self.text.clone();
        }
        vec![b'*'; displayed_length(&self.text, self.text.len(), true)]
    }

    /// The start of the character before byte `index`.
    pub fn previous_index(&self, index: usize) -> usize {
        if index == 0 {
            return 0;
        }
        let mut result = index - 1;
        while result > 0
            && self
                .text
                .get(result)
                .is_some_and(|byte| is_continuation(*byte))
        {
            result -= 1;
        }
        result
    }

    /// The start of the character after byte `index`.
    pub fn next_index(&self, index: usize) -> usize {
        if index >= self.text.len() {
            return self.text.len();
        }
        let mut result = index + 1;
        while result < self.text.len()
            && self
                .text
                .get(result)
                .is_some_and(|byte| is_continuation(*byte))
        {
            result += 1;
        }
        result
    }

    /// The lower end of the selection.
    pub fn selection_begin(&self) -> usize {
        self.caret.min(self.selection_anchor)
    }

    /// The upper end of the selection.
    pub fn selection_end(&self) -> usize {
        self.caret.max(self.selection_anchor)
    }

    /// Whether any text is selected.
    pub fn has_selection(&self) -> bool {
        self.selecting && self.caret != self.selection_anchor
    }

    /// Selects all the text.
    pub fn select_all(&mut self) {
        self.selection_anchor = 0;
        self.caret = self.text.len();
        self.selecting = true;
    }

    /// Clears the selection.
    pub fn deselect(&mut self) {
        self.selecting = false;
        self.selection_anchor = self.caret;
    }

    /// Deletes the selected text.
    pub fn erase_selection(&mut self) {
        if !self.has_selection() {
            return;
        }
        let begin = self.selection_begin();
        let end = self.selection_end();
        self.text.drain(begin..end.min(self.text.len()));
        self.caret = begin;
        self.deselect();
    }
}

impl World {
    /// The range of a control, when it is one.
    pub fn range_of(&self, node: Handle) -> Option<&RangeData> {
        self.control(node)?.kind.range()
    }

    /// Changes a range, then lets the owner of a scroll bar lay out again.
    fn change_range(&mut self, node: Handle, change: impl FnOnce(&mut RangeData)) -> bool {
        let Some(range) = self
            .control_mut(node)
            .and_then(|control| control.kind.range_mut())
        else {
            return false;
        };
        change(range);
        true
    }

    /// Sets the least value.
    pub fn range_set_minimum(&mut self, node: Handle, value: f64) {
        if self.change_range(node, |range| {
            range.minimum = value;
            range.maximum = max64(range.maximum, range.minimum);
        }) {
            self.range_refresh(node);
        }
    }

    /// Sets the greatest value.
    pub fn range_set_maximum(&mut self, node: Handle, value: f64) {
        if self.change_range(node, |range| range.maximum = max64(value, range.minimum)) {
            self.range_refresh(node);
        }
    }

    /// Sets the step.
    pub fn range_set_step(&mut self, node: Handle, value: f64) {
        if self.change_range(node, |range| range.step = max64(value, 0.0)) {
            self.range_refresh(node);
        }
    }

    /// Sets the page.
    pub fn range_set_page(&mut self, node: Handle, value: f64) {
        if self.change_range(node, |range| range.page = max64(value, 0.0)) {
            self.range_refresh(node);
        }
    }

    /// Re-applies the current value after a bound changed.
    fn range_refresh(&mut self, node: Handle) {
        if let Some(value) = self.range_of(node).map(|range| range.value) {
            self.range_set_value(node, value);
        }
    }

    /// Sets the value, limited and rounded, and tells the owner when it changed.
    pub fn range_set_value(&mut self, node: Handle, value: f64) {
        let Some(range) = self.range_of(node) else {
            return;
        };
        let target = clamp_value(range, value);
        if range.value == target {
            return;
        }
        self.change_range(node, |range| range.value = target);
        self.note(node, NoteKind::ValueChanged, target, 0, Vec::new());
        let in_scroll = self
            .control(node)
            .and_then(|control| control.parent)
            .and_then(|parent| self.control(parent))
            .is_some_and(|parent| match &parent.kind {
                Kind::Scroll(data) => {
                    data.horizontal_bar == Some(node) || data.vertical_bar == Some(node)
                }
                _ => false,
            });
        if in_scroll {
            self.queue_layout(node);
        }
    }

    /// Sets the value from a fraction of the span.
    pub fn range_set_ratio(&mut self, node: Handle, ratio: f64) {
        let Some(range) = self.range_of(node) else {
            return;
        };
        let span = max64(range.maximum - range.page - range.minimum, 0.0);
        let value = range.minimum + clamp64(ratio, 0.0, 1.0) * span;
        self.range_set_value(node, value);
    }

    /// Disables or enables a button.
    pub fn button_set_disabled(&mut self, node: Handle, disabled: bool) {
        if let Some(base) = self
            .control_mut(node)
            .and_then(|control| control.kind.button_mut())
        {
            base.disabled = disabled;
            if disabled {
                base.held = false;
            }
        }
    }

    /// Sets whether presses toggle a button.
    pub fn button_set_toggle(&mut self, node: Handle, toggle: bool) {
        if let Some(base) = self
            .control_mut(node)
            .and_then(|control| control.kind.button_mut())
        {
            base.toggle = toggle;
        }
    }

    /// Sets whether a toggle button is on, and tells the owner when it changed.
    pub fn button_set_pressed(&mut self, node: Handle, pressed: bool) {
        let Some(base) = self
            .control_mut(node)
            .and_then(|control| control.kind.button_mut())
        else {
            return;
        };
        if base.pressed == pressed {
            return;
        }
        base.pressed = pressed;
        self.note(
            node,
            NoteKind::Toggled,
            if pressed { 1.0 } else { 0.0 },
            0,
            Vec::new(),
        );
    }

    /// Presses a button: toggles it when it toggles, and tells the owner.
    pub fn button_emit(&mut self, node: Handle) {
        let Some(base) = self
            .control_mut(node)
            .and_then(|control| control.kind.button_mut())
        else {
            return;
        };
        if base.toggle {
            base.pressed = !base.pressed;
            let pressed = base.pressed;
            self.note(
                node,
                NoteKind::Toggled,
                if pressed { 1.0 } else { 0.0 },
                0,
                Vec::new(),
            );
        }
        self.note_plain(node, NoteKind::Pressed);
    }

    /// Sets the text of a label, button, check box or line edit.
    pub fn set_text(&mut self, node: Handle, text: &[u8]) {
        let Some(control) = self.control_mut(node) else {
            return;
        };
        match &mut control.kind {
            Kind::Label(data) => {
                if data.text == text {
                    return;
                }
                data.text = text.to_vec();
            }
            Kind::Button(data) => {
                if data.text == text {
                    return;
                }
                data.text = text.to_vec();
            }
            Kind::CheckBox(data) => {
                if data.text == text {
                    return;
                }
                data.text = text.to_vec();
            }
            Kind::LineEdit(_) => {
                self.line_edit_set_text(node, text);
                return;
            }
            _ => return,
        }
        self.update_minimum_size(node);
    }

    /// Replaces a line edit's text, moving the caret to its end.
    fn line_edit_set_text(&mut self, node: Handle, text: &[u8]) {
        let Some(mut data) = self.take_line_edit(node) else {
            return;
        };
        data.text = text.to_vec();
        data.caret = data.text.len();
        data.deselect();
        self.update_scroll_of(node, &mut data);
        self.put_line_edit(node, data);
    }

    /// A copy of a line edit's state, to change and put back.
    pub fn take_line_edit(&self, node: Handle) -> Option<LineEditData> {
        match &self.control(node)?.kind {
            Kind::LineEdit(data) => Some((**data).clone()),
            _ => None,
        }
    }

    /// Stores a line edit's state.
    pub fn put_line_edit(&mut self, node: Handle, data: LineEditData) {
        if let Some(Kind::LineEdit(slot)) = self.control_mut(node).map(|control| &mut control.kind)
        {
            **slot = data;
        }
    }

    /// Scrolls a line edit's text so the caret stays in view.
    pub fn update_scroll_of(&self, node: Handle, data: &mut LineEditData) {
        let font_size = self.theme_font_size(node, "font_size");
        let painter = self.painter_of(node);
        let shown = data.displayed();
        let Some(size) = self.control(node).map(|control| control.size) else {
            return;
        };
        let content = self
            .theme_stylebox(node, "normal")
            .content_rect(Rect::new(Vec2::default(), size));
        let prefix_length = displayed_length(&data.text, data.caret, data.secret).min(shown.len());
        let caret_x = painter
            .measure_text(shown.get(..prefix_length).unwrap_or_default(), font_size)
            .x;
        if caret_x - data.scroll > content.size.x {
            data.scroll = caret_x - content.size.x;
        }
        if caret_x - data.scroll < 0.0 {
            data.scroll = caret_x;
        }
        let width = painter.measure_text(&shown, font_size).x;
        data.scroll =
            voxel_math::select_clamp(data.scroll, 0.0, select_max(width - content.size.x, 0.0));
    }

    /// Keeps a line edit's caret in view.
    pub fn line_edit_update_scroll(&mut self, node: Handle) {
        let Some(mut data) = self.take_line_edit(node) else {
            return;
        };
        self.update_scroll_of(node, &mut data);
        self.put_line_edit(node, data);
    }

    /// The byte index nearest an x position of a line edit.
    pub fn line_edit_index_at(&self, node: Handle, data: &LineEditData, x: f32) -> usize {
        let font_size = self.theme_font_size(node, "font_size");
        let painter = self.painter_of(node);
        let shown = data.displayed();
        let Some(size) = self.control(node).map(|control| control.size) else {
            return 0;
        };
        let content = self
            .theme_stylebox(node, "normal")
            .content_rect(Rect::new(Vec2::default(), size));
        let origin = content.position.x - data.scroll;

        let mut best = 0;
        let mut best_distance = (x - origin).abs();
        let mut index = 0;
        while index < data.text.len() {
            index = data.next_index(index);
            let length = displayed_length(&data.text, index, data.secret).min(shown.len());
            let position = origin
                + painter
                    .measure_text(shown.get(..length).unwrap_or_default(), font_size)
                    .x;
            let distance = (x - position).abs();
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
        }
        best
    }

    /// Changes a tab's title.
    pub fn set_tab_title(&mut self, node: Handle, index: usize, title: &[u8]) {
        if let Some(Kind::Tabs(data)) = self.control_mut(node).map(|control| &mut control.kind) {
            if data.titles.len() <= index {
                data.titles.resize(index + 1, Vec::new());
            }
            if let Some(slot) = data.titles.get_mut(index) {
                *slot = title.to_vec();
            }
        }
        self.update_minimum_size(node);
    }

    /// Shows a tab, and tells the owner when the tab changed.
    pub fn set_current_tab(&mut self, node: Handle, index: usize) {
        let count = self.tab_count(node);
        let Some(Kind::Tabs(data)) = self.control_mut(node).map(|control| &mut control.kind) else {
            return;
        };
        if count == 0 {
            data.current = 0;
            return;
        }
        let target = index.min(count - 1);
        if data.current == target {
            return;
        }
        data.current = target;
        self.note(node, NoteKind::TabChanged, 0.0, target as u64, Vec::new());
        self.queue_layout(node);
    }

    /// Appends a row to a menu.
    pub fn menu_add_item(&mut self, node: Handle, item: MenuItem) {
        if let Some(Kind::PopupMenu(data)) = self.control_mut(node).map(|control| &mut control.kind)
        {
            data.items.push(item);
        }
        self.update_minimum_size(node);
    }

    /// Removes every row of a menu.
    pub fn menu_clear(&mut self, node: Handle) {
        if let Some(Kind::PopupMenu(data)) = self.control_mut(node).map(|control| &mut control.kind)
        {
            data.items.clear();
            data.hovered = None;
        }
        self.update_minimum_size(node);
    }

    /// Enables or disables a row of a menu.
    pub fn menu_set_disabled(&mut self, node: Handle, index: usize, disabled: bool) {
        if let Some(Kind::PopupMenu(data)) = self.control_mut(node).map(|control| &mut control.kind)
            && let Some(item) = data.items.get_mut(index)
        {
            item.disabled = disabled;
        }
    }

    /// Ticks or unticks a row of a menu.
    pub fn menu_set_checked(&mut self, node: Handle, index: usize, checked: bool) {
        if let Some(Kind::PopupMenu(data)) = self.control_mut(node).map(|control| &mut control.kind)
            && let Some(item) = data.items.get_mut(index)
        {
            item.checked = checked;
        }
    }
}
