//! Routing input through an interface: hover, the control a held button went
//! down on, keyboard focus and its navigation, and popups.

use std::sync::Arc;

use voxel_slot::Handle;

use crate::drawlist::ListPainter;
use crate::event::{Event, EventKind, NoteKind, key};
use crate::flags::{FocusMode, MouseFilter, Side};
use crate::geometry::{Rect, Vec2};
use crate::kind::Kind;
use crate::painter::{NullPainter, Painter};
use crate::world::{UiState, World};

/// How much an off-axis offset counts against a focus candidate.
const CROSS_AXIS_WEIGHT: f32 = 4.0;

/// Whether a key moves focus between controls.
fn is_navigation_key(code: u8) -> bool {
    matches!(
        code,
        key::TAB | key::LEFT | key::RIGHT | key::UP | key::DOWN
    )
}

impl World {
    /// A new interface with a theme and a root control, which ignores the
    /// pointer.
    pub fn create_ui(&mut self, theme: Option<Handle>) -> Handle {
        let root = self.create_control_of(Kind::Control);
        if let Some(control) = self.control_mut(root) {
            control.mouse_filter = MouseFilter::Ignore;
        }
        let ui = self.uis.insert(UiState {
            root,
            theme,
            painter: Arc::new(NullPainter) as Arc<dyn Painter>,
            list: None,
            viewport: Rect::default(),
            interactive: true,
            layout_dirty: true,
            popups: Vec::new(),
            hovered: None,
            mouse_focus: None,
            key_focus: None,
            mouse_focus_button: 0,
            mouse_held: false,
            wants_mouse: false,
            wants_keyboard: false,
        });
        if let Some(control) = self.control_mut(root) {
            control.name = b"root".to_vec();
            control.ui = Some(ui);
        }
        self.propagate_theme_changed(root);
        ui
    }

    /// Removes an interface; its controls stay but belong to none.
    pub fn destroy_ui(&mut self, ui: Handle) {
        let Some(root) = self.uis.get(ui).map(|state| state.root) else {
            return;
        };
        self.propagate_ui(root, None);
        self.uis.remove(ui);
        self.destroy_tree(root);
    }

    /// Makes an interface measure and draw through a recording painter, whose
    /// font is loaded from `font`; without one it measures with fixed ratios
    /// as the null painter does.
    pub fn enable_drawing(&mut self, ui: Handle, font: Option<Vec<u8>>) {
        if let Some(state) = self.uis.get_mut(ui) {
            let list = Arc::new(ListPainter::new());
            if let Some(bytes) = font {
                list.load_font(bytes);
            }
            state.painter = Arc::clone(&list) as Arc<dyn Painter>;
            state.list = Some(list);
            state.layout_dirty = true;
        }
    }

    /// Sets the fallback theme, notifies every control and queues a layout.
    pub fn set_ui_theme(&mut self, ui: Handle, theme: Option<Handle>) {
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        state.theme = theme;
        let root = state.root;
        self.propagate_theme_changed(root);
        if let Some(state) = self.uis.get_mut(ui) {
            state.layout_dirty = true;
        }
    }

    /// Sets the rectangle the root fills, and queues a layout when it changes.
    pub fn set_viewport_rect(&mut self, ui: Handle, rect: Rect) {
        if let Some(state) = self.uis.get_mut(ui) {
            if state.viewport == rect {
                return;
            }
            state.viewport = rect;
            state.layout_dirty = true;
        }
    }

    /// Enables or disables input; disabling drops hover, capture and focus.
    pub fn set_interactive(&mut self, ui: Handle, interactive: bool) {
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        if state.interactive == interactive {
            return;
        }
        state.interactive = interactive;
        if !interactive {
            self.set_hovered(ui, None);
            self.set_focus(ui, None);
            if let Some(state) = self.uis.get_mut(ui) {
                state.mouse_focus = None;
                state.mouse_held = false;
                state.wants_mouse = false;
                state.wants_keyboard = false;
            }
        }
    }

    /// Fits the root to the viewport and, when a layout is queued, lays out the
    /// tree and the open popups.
    pub fn update_ui(&mut self, ui: Handle) {
        let Some(state) = self.uis.get(ui) else {
            return;
        };
        let (root, viewport) = (state.root, state.viewport);
        self.set_rect(root, viewport);
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        if !state.layout_dirty {
            return;
        }
        state.layout_dirty = false;
        let popups = state.popups.clone();
        self.layout(root);
        for popup in popups {
            let minimum = self.combined_minimum(popup);
            self.set_size(popup, minimum);
            self.layout(popup);
        }
    }

    /// Drops hover, capture, focus and popup tracking that refer to a control
    /// or its descendants.
    pub fn forget(&mut self, ui: Handle, node: Handle) {
        let Some(state) = self.uis.get(ui) else {
            return;
        };
        let hovered = state.hovered;
        let mouse_focus = state.mouse_focus;
        let key_focus = state.key_focus;
        let popup = state
            .popups
            .iter()
            .position(|popup| self.is_ancestor_of(node, *popup));
        let drop_hover = hovered.is_some_and(|control| self.is_ancestor_of(node, control));
        let drop_capture = mouse_focus.is_some_and(|control| self.is_ancestor_of(node, control));
        let drop_focus = key_focus.is_some_and(|control| self.is_ancestor_of(node, control));
        if drop_hover && let Some(control) = hovered.and_then(|control| self.control_mut(control)) {
            control.hovered = false;
        }
        if let Some(state) = self.uis.get_mut(ui) {
            if drop_hover {
                state.hovered = None;
            }
            if drop_capture {
                state.mouse_focus = None;
                state.mouse_held = false;
            }
            if drop_focus {
                state.key_focus = None;
            }
            if let Some(index) = popup {
                state.popups.remove(index);
            }
        }
    }

    /// Moves keyboard focus, telling the controls that lose and gain it.
    pub fn set_focus(&mut self, ui: Handle, control: Option<Handle>) {
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        if state.key_focus == control {
            return;
        }
        let previous = state.key_focus.take();
        if let Some(previous) = previous {
            self.focus_exited(previous);
            self.note_plain(previous, NoteKind::FocusExited);
        }
        if let Some(state) = self.uis.get_mut(ui) {
            state.key_focus = control;
        }
        if let Some(control) = control {
            self.focus_entered(control);
            self.note_plain(control, NoteKind::FocusEntered);
        }
    }

    /// What a control does on losing focus.
    fn focus_exited(&mut self, node: Handle) {
        let Some(control) = self.control_mut(node) else {
            return;
        };
        match &mut control.kind {
            Kind::Button(data) => data.base.held = false,
            Kind::CheckBox(data) => data.base.held = false,
            Kind::LineEdit(data) => {
                data.deselect();
                data.dragging = false;
            }
            _ => {}
        }
    }

    /// What a control does on gaining focus.
    fn focus_entered(&mut self, node: Handle) {
        if matches!(
            self.control(node).map(|control| &control.kind),
            Some(Kind::LineEdit(_))
        ) {
            self.line_edit_update_scroll(node);
        }
    }

    /// Gives a control keyboard focus when it can take it.
    pub fn grab_focus(&mut self, node: Handle) {
        let Some(control) = self.control(node) else {
            return;
        };
        if control.focus_mode == FocusMode::None {
            return;
        }
        if let Some(ui) = control.ui {
            self.set_focus(ui, Some(node));
        }
    }

    /// Clears keyboard focus when the control holds it.
    pub fn release_focus(&mut self, node: Handle) {
        if !self.has_focus(node) {
            return;
        }
        if let Some(ui) = self.ui_of(node) {
            self.set_focus(ui, None);
        }
    }

    /// Changes the control the pointer is over, telling those concerned.
    pub fn set_hovered(&mut self, ui: Handle, control: Option<Handle>) {
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        if state.hovered == control {
            return;
        }
        let previous = state.hovered.take();
        if let Some(previous) = previous {
            if let Some(entry) = self.control_mut(previous) {
                entry.hovered = false;
                match &mut entry.kind {
                    Kind::Button(data) => data.base.held = false,
                    Kind::CheckBox(data) => data.base.held = false,
                    Kind::PopupMenu(data) => data.hovered = None,
                    _ => {}
                }
            }
            self.note_plain(previous, NoteKind::MouseExited);
        }
        if let Some(state) = self.uis.get_mut(ui) {
            state.hovered = control;
        }
        if let Some(control) = control {
            if let Some(entry) = self.control_mut(control) {
                entry.hovered = true;
            }
            self.note_plain(control, NoteKind::MouseEntered);
        }
    }

    /// Finds the topmost control inside a subtree that accepts the mouse at a
    /// position.
    fn find_at(&self, node: Handle, position: Vec2) -> Option<Handle> {
        let control = self.control(node)?;
        if !control.visible {
            return None;
        }
        let local = position - self.global_position(node);
        if control.clip_contents && !self.has_point(node, local) {
            return None;
        }
        for child in control.children.iter().rev() {
            if self
                .control(*child)
                .is_some_and(|entry| entry.kind.is_top_level())
            {
                continue;
            }
            if let Some(found) = self.find_at(*child, position) {
                return Some(found);
            }
        }
        if control.mouse_filter == MouseFilter::Ignore {
            return None;
        }
        if self.has_point(node, local) {
            Some(node)
        } else {
            None
        }
    }

    /// The topmost control that accepts the mouse at a viewport position.
    pub fn control_at(&self, ui: Handle, position: Vec2) -> Option<Handle> {
        let state = self.uis.get(ui)?;
        for popup in state.popups.iter().rev() {
            if let Some(found) = self.find_at(*popup, position) {
                return Some(found);
            }
        }
        self.find_at(state.root, position)
    }

    /// Sends an event to a control and up through its ancestors until one
    /// consumes it or stops it.
    fn deliver(&mut self, target: Handle, event: &Event) {
        let mut current = Some(target);
        while let Some(node) = current {
            let Some(control) = self.control(node) else {
                return;
            };
            if control.mouse_filter != MouseFilter::Ignore {
                let mut local = event.clone();
                local.local = event.position - self.global_position(node);
                if self.gui_input(node, &local) {
                    return;
                }
            }
            let Some(control) = self.control(node) else {
                return;
            };
            if control.mouse_filter == MouseFilter::Stop
                && event.kind() != EventKind::Key
                && event.kind() != EventKind::Text
            {
                return;
            }
            if control.kind.is_top_level() {
                return;
            }
            current = control.parent;
        }
    }

    /// Routes one input event.
    pub fn process_event(&mut self, ui: Handle, event: &Event) {
        if !self.uis.get(ui).is_some_and(|state| state.interactive) {
            return;
        }
        match event.kind() {
            EventKind::MouseMotion => self.route_mouse_motion(ui, event),
            EventKind::MouseButton => self.route_mouse_button(ui, event),
            EventKind::MouseWheel => self.route_mouse_wheel(ui, event),
            EventKind::Key => self.route_key(ui, event),
            EventKind::Text => self.route_text(ui, event),
        }
    }

    /// Updates what the interface says it wants after a batch of events.
    pub fn finish_events(&mut self, ui: Handle) {
        if let Some(state) = self.uis.get_mut(ui) {
            if !state.interactive {
                return;
            }
            state.wants_mouse =
                state.hovered.is_some() || state.mouse_held || !state.popups.is_empty();
            state.wants_keyboard = state.key_focus.is_some();
        }
    }

    /// Moves hover and delivers motion to the captured or hovered control.
    fn route_mouse_motion(&mut self, ui: Handle, event: &Event) {
        let target = self.control_at(ui, event.position);
        self.set_hovered(ui, target);
        let Some(state) = self.uis.get(ui) else {
            return;
        };
        let receiver = if state.mouse_held {
            state.mouse_focus
        } else {
            target
        };
        if let Some(receiver) = receiver {
            self.deliver(receiver, event);
        }
    }

    /// Handles popup dismissal, focus and capture, then delivers a button
    /// event.
    fn route_mouse_button(&mut self, ui: Handle, event: &Event) {
        if event.pressed {
            let mut target = self.control_at(ui, event.position);
            let popups = self
                .uis
                .get(ui)
                .map(|state| state.popups.clone())
                .unwrap_or_default();
            if !popups.is_empty() {
                let mut closing = Vec::new();
                for popup in &popups {
                    let inside = target.is_some_and(|control| {
                        control == *popup || self.find_at(*popup, event.position).is_some()
                    });
                    let closes = self
                        .control(*popup)
                        .and_then(|control| control.kind.popup())
                        .is_some_and(|data| data.close_on_outside_click);
                    if !inside && closes {
                        closing.push(*popup);
                    }
                }
                for popup in &closing {
                    self.close_popup(ui, *popup);
                }
                if !closing.is_empty() {
                    target = self.control_at(ui, event.position);
                }
            }
            if let Some(state) = self.uis.get_mut(ui) {
                state.mouse_focus = target;
                state.mouse_held = target.is_some();
                state.mouse_focus_button = event.button;
            }
            match target {
                None => self.set_focus(ui, None),
                Some(target) => {
                    let mut focusable = Some(target);
                    while let Some(candidate) = focusable {
                        let Some(control) = self.control(candidate) else {
                            focusable = None;
                            break;
                        };
                        if control.focus_mode != FocusMode::None {
                            break;
                        }
                        focusable = control.parent;
                    }
                    self.set_focus(ui, focusable);
                }
            }
            if let Some(target) = target {
                self.deliver(target, event);
            }
            return;
        }

        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        let receiver = state.mouse_focus;
        if event.button == state.mouse_focus_button {
            state.mouse_held = false;
        }
        if let Some(receiver) = receiver {
            self.deliver(receiver, event);
        }
        let held = self.uis.get(ui).is_some_and(|state| state.mouse_held);
        if !held {
            if let Some(state) = self.uis.get_mut(ui) {
                state.mouse_focus = None;
            }
            let under = self.control_at(ui, event.position);
            self.set_hovered(ui, under);
        }
    }

    /// Delivers a wheel event to the control under the pointer.
    fn route_mouse_wheel(&mut self, ui: Handle, event: &Event) {
        if let Some(target) = self.control_at(ui, event.position) {
            self.deliver(target, event);
        }
    }

    /// Delivers a key event to the focused control, then handles Escape and the
    /// navigation keys.
    fn route_key(&mut self, ui: Handle, event: &Event) {
        let focus = self.uis.get(ui).and_then(|state| state.key_focus);
        if let Some(focus) = focus {
            let mut current = Some(focus);
            while let Some(node) = current {
                let mut local = event.clone();
                local.local = event.position - self.global_position(node);
                if self.gui_input(node, &local) {
                    return;
                }
                let Some(control) = self.control(node) else {
                    break;
                };
                if control.kind.is_top_level() {
                    break;
                }
                current = control.parent;
            }
        }
        let topmost = self
            .uis
            .get(ui)
            .and_then(|state| state.popups.last().copied());
        if event.pressed
            && event.key == key::ESCAPE
            && let Some(popup) = topmost
        {
            self.close_popup(ui, popup);
            return;
        }
        if event.pressed && is_navigation_key(event.key) {
            self.navigate(ui, event);
        }
    }

    /// Delivers text input to the focused control.
    fn route_text(&mut self, ui: Handle, event: &Event) {
        let Some(focus) = self.uis.get(ui).and_then(|state| state.key_focus) else {
            return;
        };
        let mut local = event.clone();
        local.local = event.position - self.global_position(focus);
        self.gui_input(focus, &local);
    }

    /// Maps Tab and the arrow keys to focus movement.
    fn navigate(&mut self, ui: Handle, event: &Event) {
        match event.key {
            key::TAB => {
                if event.shift {
                    self.focus_previous(ui);
                } else {
                    self.focus_next(ui);
                }
            }
            key::LEFT => self.focus_direction(ui, Side::Left),
            key::RIGHT => self.focus_direction(ui, Side::Right),
            key::UP => self.focus_direction(ui, Side::Top),
            key::DOWN => self.focus_direction(ui, Side::Bottom),
            _ => {}
        }
    }

    /// Appends the visible focusable controls of a subtree in tree order.
    fn collect_focusable(&self, node: Handle, out: &mut Vec<Handle>) {
        let Some(control) = self.control(node) else {
            return;
        };
        if !control.visible {
            return;
        }
        if control.focus_mode != FocusMode::None {
            out.push(node);
        }
        for child in &control.children {
            self.collect_focusable(*child, out);
        }
    }

    /// The controls Tab walks: the topmost popup's when one is open.
    fn focus_order(&self, ui: Handle) -> Vec<Handle> {
        let mut order = Vec::new();
        if let Some(state) = self.uis.get(ui) {
            match state.popups.last() {
                None => self.collect_focusable(state.root, &mut order),
                Some(popup) => self.collect_focusable(*popup, &mut order),
            }
        }
        order
    }

    /// Focuses the next control in tree order, or the override of the focused
    /// control.
    pub fn focus_next(&mut self, ui: Handle) {
        let focus = self.uis.get(ui).and_then(|state| state.key_focus);
        if let Some(next) = focus
            .and_then(|focus| self.control(focus))
            .and_then(|control| control.focus_next)
        {
            self.set_focus(ui, Some(next));
            return;
        }
        let order = self.focus_order(ui);
        if order.is_empty() {
            return;
        }
        let current = focus.and_then(|focus| order.iter().position(|entry| *entry == focus));
        match current {
            Some(index) if index + 1 < order.len() => {
                self.set_focus(ui, order.get(index + 1).copied())
            }
            _ => self.set_focus(ui, order.first().copied()),
        }
    }

    /// Focuses the previous control in tree order, or the override of the
    /// focused control.
    pub fn focus_previous(&mut self, ui: Handle) {
        let focus = self.uis.get(ui).and_then(|state| state.key_focus);
        if let Some(previous) = focus
            .and_then(|focus| self.control(focus))
            .and_then(|control| control.focus_previous)
        {
            self.set_focus(ui, Some(previous));
            return;
        }
        let order = self.focus_order(ui);
        if order.is_empty() {
            return;
        }
        let current = focus.and_then(|focus| order.iter().position(|entry| *entry == focus));
        match current {
            Some(index) if index > 0 => self.set_focus(ui, order.get(index - 1).copied()),
            _ => self.set_focus(ui, order.last().copied()),
        }
    }

    /// Focuses the nearest control toward a side, or the explicit neighbour.
    pub fn focus_direction(&mut self, ui: Handle, side: Side) {
        let Some(focus) = self.uis.get(ui).and_then(|state| state.key_focus) else {
            self.focus_next(ui);
            return;
        };
        if let Some(neighbor) = self
            .control(focus)
            .and_then(|control| control.focus_neighbor[side.index()])
        {
            self.set_focus(ui, Some(neighbor));
            return;
        }

        let Some(root) = self.uis.get(ui).map(|state| state.root) else {
            return;
        };
        let mut order = Vec::new();
        self.collect_focusable(root, &mut order);
        let from = self.global_rect(focus).center();
        let mut best: Option<Handle> = None;
        let mut best_score = f32::MAX;
        for candidate in order {
            if candidate == focus {
                continue;
            }
            let to = self.global_rect(candidate).center();
            let delta = to - from;
            let matches = (side == Side::Left && delta.x < -0.5)
                || (side == Side::Right && delta.x > 0.5)
                || (side == Side::Top && delta.y < -0.5)
                || (side == Side::Bottom && delta.y > 0.5);
            if !matches {
                continue;
            }
            let horizontal = side == Side::Left || side == Side::Right;
            let along = if horizontal {
                delta.x.abs()
            } else {
                delta.y.abs()
            };
            let across = if horizontal {
                delta.y.abs()
            } else {
                delta.x.abs()
            };
            let score = along + across * CROSS_AXIS_WEIGHT;
            if score < best_score {
                best_score = score;
                best = Some(candidate);
            }
        }
        if let Some(best) = best {
            self.set_focus(ui, Some(best));
        }
    }

    /// The rectangle of a control relative to the root.
    pub fn global_rect(&self, node: Handle) -> Rect {
        Rect::new(
            self.global_position(node),
            self.control(node)
                .map_or(Vec2::default(), |control| control.size),
        )
    }

    /// Shows a popup at a position and tracks it above the tree.
    pub fn open_popup(&mut self, ui: Handle, popup: Handle, position: Vec2) {
        if !self.is_live(popup) {
            return;
        }
        if let Some(state) = self.uis.get_mut(ui)
            && !state.popups.contains(&popup)
        {
            state.popups.push(popup);
        }
        if let Some(data) = self
            .control_mut(popup)
            .and_then(|control| control.kind.popup_mut())
        {
            data.open = true;
        }
        self.set_visible(popup, true);
        self.set_position(popup, position);
        let minimum = self.combined_minimum(popup);
        self.set_size(popup, minimum);
        if let Some(state) = self.uis.get_mut(ui) {
            state.layout_dirty = true;
        }
    }

    /// Hides a popup and tells its owner.
    pub fn close_popup(&mut self, ui: Handle, popup: Handle) {
        let Some(state) = self.uis.get_mut(ui) else {
            return;
        };
        let Some(index) = state.popups.iter().position(|entry| *entry == popup) else {
            return;
        };
        state.popups.remove(index);
        if let Some(data) = self
            .control_mut(popup)
            .and_then(|control| control.kind.popup_mut())
        {
            data.open = false;
        }
        self.set_visible(popup, false);
        self.note_plain(popup, NoteKind::PopupClosed);
        if let Some(state) = self.uis.get_mut(ui) {
            state.layout_dirty = true;
        }
    }

    /// Closes every open popup, topmost first.
    pub fn close_all_popups(&mut self, ui: Handle) {
        while let Some(popup) = self
            .uis
            .get(ui)
            .and_then(|state| state.popups.last().copied())
        {
            self.close_popup(ui, popup);
        }
    }
}
