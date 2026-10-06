//! Drawing the tree: each kind of control draws itself in its own coordinates
//! and the walk translates between them.

use voxel_math::{select_max, select_min};
use voxel_slot::Handle;

use crate::flags::{FillMode, StretchMode};
use crate::geometry::{Rect, Vec2};
use crate::kind::{ButtonBase, Kind};
use crate::painter::Painter;
use crate::widgets::{displayed_length, range_ratio};
use crate::world::World;

/// How a button looks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ButtonLook {
    /// At rest.
    Normal,
    /// Under the pointer.
    Hover,
    /// Held or on.
    Pressed,
    /// Unavailable.
    Disabled,
}

impl World {
    /// Whether a control holds keyboard focus.
    pub fn has_focus(&self, node: Handle) -> bool {
        self.ui_of(node)
            .and_then(|ui| self.uis.get(ui))
            .is_some_and(|ui| ui.key_focus == Some(node))
    }

    /// How a button looks now.
    fn button_look(&self, node: Handle, base: &ButtonBase) -> ButtonLook {
        if base.disabled {
            return ButtonLook::Disabled;
        }
        if base.held || (base.toggle && base.pressed) {
            return ButtonLook::Pressed;
        }
        if self.control(node).is_some_and(|control| control.hovered) {
            return ButtonLook::Hover;
        }
        ButtonLook::Normal
    }

    /// The rectangle of a slider's grabber.
    pub fn slider_grabber_rect(&self, node: Handle) -> Rect {
        let Some(control) = self.control(node) else {
            return Rect::default();
        };
        let Kind::Slider(data) = &control.kind else {
            return Rect::default();
        };
        let size = control.size;
        let grabber = self.theme_constant(node, "grabber_size");
        let amount = range_ratio(&data.range) as f32;
        if data.vertical {
            let travel = select_max(size.y - grabber, 0.0);
            let y = travel * (1.0 - amount);
            return Rect::new(
                Vec2::new((size.x - grabber) * 0.5, y),
                Vec2::new(grabber, grabber),
            );
        }
        let travel = select_max(size.x - grabber, 0.0);
        Rect::new(
            Vec2::new(travel * amount, (size.y - grabber) * 0.5),
            Vec2::new(grabber, grabber),
        )
    }

    /// The rectangle of a scroll bar's grabber.
    pub fn scroll_bar_grabber_rect(&self, node: Handle) -> Rect {
        let Some(control) = self.control(node) else {
            return Rect::default();
        };
        let Kind::ScrollBar(data) = &control.kind else {
            return Rect::default();
        };
        let size = control.size;
        let range = &data.range;
        let extent = if data.vertical { size.y } else { size.x };
        let span = range.maximum - range.minimum;
        let visible = if range.page > 0.0 { range.page } else { span };
        let proportion = if span > 0.0 {
            (visible / span).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        let minimum_grabber = select_min(self.theme_constant(node, "minimum_grabber"), extent);
        let length = select_max(extent * proportion, minimum_grabber);
        let travel = select_max(extent - length, 0.0);
        let amount = range_ratio(range) as f32;
        let offset = travel * amount;
        if data.vertical {
            Rect::new(Vec2::new(0.0, offset), Vec2::new(size.x, length))
        } else {
            Rect::new(Vec2::new(offset, 0.0), Vec2::new(length, size.y))
        }
    }

    /// The rectangle a texture is drawn into.
    fn texture_draw_rect(&self, node: Handle) -> Rect {
        let Some(control) = self.control(node) else {
            return Rect::default();
        };
        let Kind::TextureRect(data) = &control.kind else {
            return Rect::default();
        };
        let area = control.size;
        let texture_size = data.texture_size;
        match data.stretch {
            StretchMode::Scale | StretchMode::Tile => Rect::new(Vec2::default(), area),
            StretchMode::Keep => Rect::new(Vec2::default(), texture_size),
            StretchMode::KeepCentered => Rect::new((area - texture_size) * 0.5, texture_size),
            StretchMode::KeepAspect | StretchMode::KeepAspectCentered => {
                if texture_size.x <= 0.0 || texture_size.y <= 0.0 {
                    return Rect::new(Vec2::default(), area);
                }
                let scale = select_min(area.x / texture_size.x, area.y / texture_size.y);
                let scaled = texture_size * scale;
                let position = if data.stretch == StretchMode::KeepAspectCentered {
                    (area - scaled) * 0.5
                } else {
                    Vec2::default()
                };
                Rect::new(position, scaled)
            }
        }
    }

    /// Draws a control in its own coordinates, without its children.
    fn draw_control(&self, node: Handle, painter: &dyn Painter) {
        let Some(control) = self.control(node) else {
            return;
        };
        let size = control.size;
        let area = Rect::new(Vec2::default(), size);
        let tint = self.effective_modulate(node);
        match &control.kind {
            Kind::Control | Kind::Margin | Kind::Center | Kind::Grid(_) | Kind::Box(_) => {}
            Kind::Panel | Kind::PanelContainer | Kind::Popup(_) => {
                self.theme_stylebox(node, "panel").draw(painter, area, tint);
            }
            Kind::Label(data) => {
                if data.text.is_empty() {
                    return;
                }
                let font_size = self.theme_font_size(node, "font_size");
                let spacing = self.theme_constant(node, "line_spacing");
                let color = self.theme_color(node, "font_color").modulated(tint);
                let lines: Vec<&[u8]> = data.text.split(|byte| *byte == b'\n').collect();
                let line_height = painter.metrics(font_size).line_height;
                let total = line_height * lines.len() as f32 + spacing * (lines.len() - 1) as f32;
                let mut y = data.vertical.offset(size.y, total);
                for line in lines {
                    let measured = painter.measure_text(line, font_size);
                    let x = data.horizontal.offset(size.x, measured.x);
                    painter.draw_text(Vec2::new(x, y), line, font_size, color);
                    y += line_height + spacing;
                }
            }
            Kind::TextureRect(data) => {
                if data.texture == 0 {
                    return;
                }
                let mut uv = Rect::new(Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0));
                if data.stretch == StretchMode::Tile
                    && data.texture_size.x > 0.0
                    && data.texture_size.y > 0.0
                {
                    uv.size = Vec2::new(size.x / data.texture_size.x, size.y / data.texture_size.y);
                }
                if data.flip_h {
                    uv.position.x += uv.size.x;
                    uv.size.x = -uv.size.x;
                }
                if data.flip_v {
                    uv.position.y += uv.size.y;
                    uv.size.y = -uv.size.y;
                }
                painter.fill_texture_rect(self.texture_draw_rect(node), data.texture, uv, tint);
            }
            Kind::Button(data) => self.draw_button(node, painter, data),
            Kind::CheckBox(data) => self.draw_check_box(node, painter, &data.base, &data.text),
            Kind::ProgressBar(data) => {
                self.theme_stylebox(node, "background")
                    .draw(painter, area, tint);
                let amount = range_ratio(&data.range) as f32;
                if amount > 0.0 {
                    let mut filled = area;
                    match data.fill {
                        FillMode::BeginToEnd => filled.size.x = area.size.x * amount,
                        FillMode::EndToBegin => {
                            filled.size.x = area.size.x * amount;
                            filled.position.x = area.size.x - filled.size.x;
                        }
                        FillMode::TopToBottom => filled.size.y = area.size.y * amount,
                        FillMode::BottomToTop => {
                            filled.size.y = area.size.y * amount;
                            filled.position.y = area.size.y - filled.size.y;
                        }
                    }
                    self.theme_stylebox(node, "fill")
                        .draw(painter, filled, tint);
                }
                if !data.show_percentage {
                    return;
                }
                let font_size = self.theme_font_size(node, "font_size");
                let percent = (range_ratio(&data.range) * 100.0).round() as i32;
                let text = format!("{percent}%");
                let measured = painter.measure_text(text.as_bytes(), font_size);
                let position = Vec2::new((size.x - measured.x) * 0.5, (size.y - measured.y) * 0.5);
                painter.draw_text(
                    position,
                    text.as_bytes(),
                    font_size,
                    self.theme_color(node, "font_color").modulated(tint),
                );
            }
            Kind::Slider(data) => {
                let thickness = self.theme_constant(node, "thickness");
                let grabber = self.theme_constant(node, "grabber_size");
                let track = if data.vertical {
                    Rect::new(
                        Vec2::new((size.x - thickness) * 0.5, grabber * 0.5),
                        Vec2::new(thickness, select_max(size.y - grabber, 0.0)),
                    )
                } else {
                    Rect::new(
                        Vec2::new(grabber * 0.5, (size.y - thickness) * 0.5),
                        Vec2::new(select_max(size.x - grabber, 0.0), thickness),
                    )
                };
                self.theme_stylebox(node, "slider")
                    .draw(painter, track, tint);

                let mut filled = track;
                let amount = range_ratio(&data.range) as f32;
                if data.vertical {
                    filled.size.y = track.size.y * amount;
                    filled.position.y = track.position.y + track.size.y - filled.size.y;
                } else {
                    filled.size.x = track.size.x * amount;
                }
                self.theme_stylebox(node, "grabber_area")
                    .draw(painter, filled, tint);

                let knob = if control.hovered || data.grabbing {
                    self.theme_color(node, "grabber_hover_color")
                } else {
                    self.theme_color(node, "grabber_color")
                };
                let knob_rect = self.slider_grabber_rect(node);
                painter.fill_rect(knob_rect, knob.modulated(tint), knob_rect.size.x * 0.5);
            }
            Kind::ScrollBar(data) => {
                self.theme_stylebox(node, "scroll")
                    .draw(painter, area, tint);
                let style = if control.hovered || data.grabbing {
                    "grabber_hover"
                } else {
                    "grabber"
                };
                self.theme_stylebox(node, style).draw(
                    painter,
                    self.scroll_bar_grabber_rect(node),
                    tint,
                );
            }
            Kind::LineEdit(data) => self.draw_line_edit(node, painter, data),
            Kind::Scroll(_) => {}
            Kind::Tabs(data) => {
                self.draw_tabs(node, painter, data.current);
            }
            Kind::PopupMenu(_) => self.draw_menu(node, painter),
        }
    }

    /// Draws a button.
    fn draw_button(&self, node: Handle, painter: &dyn Painter, data: &crate::kind::ButtonData) {
        let Some(control) = self.control(node) else {
            return;
        };
        let tint = self.effective_modulate(node);
        let area = Rect::new(Vec2::default(), control.size);
        let (style, color_name) = match self.button_look(node, &data.base) {
            ButtonLook::Disabled => ("disabled", "font_disabled_color"),
            ButtonLook::Pressed => ("pressed", "font_pressed_color"),
            ButtonLook::Hover => ("hover", "font_hover_color"),
            ButtonLook::Normal => ("normal", "font_color"),
        };
        self.theme_stylebox(node, style).draw(painter, area, tint);
        if self.has_focus(node) {
            self.theme_stylebox(node, "focus").draw(painter, area, tint);
        }

        let content = self.theme_stylebox(node, style).content_rect(area);
        let font_size = self.theme_font_size(node, "font_size");
        let measured = painter.measure_text(&data.text, font_size);
        let separation = if data.icon != 0 && !data.text.is_empty() {
            self.theme_constant(node, "h_separation")
        } else {
            0.0
        };
        let used = measured.x
            + separation
            + if data.icon != 0 {
                data.icon_size.x
            } else {
                0.0
            };

        let mut x = content.position.x;
        match data.alignment {
            crate::flags::HorizontalAlignment::Left => {}
            crate::flags::HorizontalAlignment::Center => x += (content.size.x - used) * 0.5,
            crate::flags::HorizontalAlignment::Right => x += content.size.x - used,
        }

        if data.icon != 0 {
            let icon_rect = Rect::new(
                Vec2::new(
                    x,
                    content.position.y + (content.size.y - data.icon_size.y) * 0.5,
                ),
                data.icon_size,
            );
            painter.fill_texture_rect(
                icon_rect,
                data.icon,
                Rect::new(Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)),
                tint,
            );
            x += data.icon_size.x + separation;
        }

        if data.text.is_empty() {
            return;
        }
        let y = content.position.y + (content.size.y - measured.y) * 0.5;
        painter.draw_text(
            Vec2::new(x, y),
            &data.text,
            font_size,
            self.theme_color(node, color_name).modulated(tint),
        );
    }

    /// Draws a check box.
    fn draw_check_box(&self, node: Handle, painter: &dyn Painter, base: &ButtonBase, text: &[u8]) {
        let Some(control) = self.control(node) else {
            return;
        };
        let tint = self.effective_modulate(node);
        let area = Rect::new(Vec2::default(), control.size);
        let normal = self.theme_stylebox(node, "normal");
        normal.draw(painter, area, tint);
        if self.has_focus(node) {
            self.theme_stylebox(node, "focus").draw(painter, area, tint);
        }

        let content = normal.content_rect(area);
        let box_size = self.theme_constant(node, "box_size");
        let box_rect = Rect::new(
            Vec2::new(
                content.position.x,
                content.position.y + (content.size.y - box_size) * 0.5,
            ),
            Vec2::new(box_size, box_size),
        );
        painter.fill_rect(
            box_rect,
            self.theme_color(node, "box_color").modulated(tint),
            3.0,
        );
        painter.stroke_rect(
            box_rect,
            self.theme_color(node, "box_border_color").modulated(tint),
            1.0,
            3.0,
        );
        if base.pressed {
            let mark = box_rect.grow(-box_size * 0.25);
            painter.fill_rect(
                mark,
                self.theme_color(node, "check_color").modulated(tint),
                2.0,
            );
        }

        if text.is_empty() {
            return;
        }
        let font_size = self.theme_font_size(node, "font_size");
        let measured = painter.measure_text(text, font_size);
        let color_key = if base.disabled {
            "font_disabled_color"
        } else {
            "font_color"
        };
        painter.draw_text(
            Vec2::new(
                box_rect.right() + self.theme_constant(node, "h_separation"),
                content.position.y + (content.size.y - measured.y) * 0.5,
            ),
            text,
            font_size,
            self.theme_color(node, color_key).modulated(tint),
        );
    }

    /// Draws a line edit.
    fn draw_line_edit(
        &self,
        node: Handle,
        painter: &dyn Painter,
        data: &crate::kind::LineEditData,
    ) {
        let Some(control) = self.control(node) else {
            return;
        };
        let tint = self.effective_modulate(node);
        let area = Rect::new(Vec2::default(), control.size);
        let focused = self.has_focus(node);
        let style = if !data.editable {
            "read_only"
        } else if focused {
            "focus"
        } else {
            "normal"
        };
        self.theme_stylebox(node, style).draw(painter, area, tint);

        let frame = self.theme_stylebox(node, "normal");
        let content = frame.content_rect(area);
        let font_size = self.theme_font_size(node, "font_size");
        let shown = data.displayed();
        let line_height = painter.metrics(font_size).line_height;
        let baseline = content.position.y + (content.size.y - line_height) * 0.5;

        painter.push_clip(Rect::new(painter.offset() + content.position, content.size));

        let prefix = |index: usize| -> &[u8] {
            let length = displayed_length(&data.text, index, data.secret).min(shown.len());
            shown.get(..length).unwrap_or_default()
        };

        if shown.is_empty() && !data.placeholder.is_empty() {
            painter.draw_text(
                Vec2::new(content.position.x, baseline),
                &data.placeholder,
                font_size,
                self.theme_color(node, "placeholder_color").modulated(tint),
            );
        }

        if data.has_selection() {
            let from = painter
                .measure_text(prefix(data.selection_begin()), font_size)
                .x;
            let to = painter
                .measure_text(prefix(data.selection_end()), font_size)
                .x;
            painter.fill_rect(
                Rect::new(
                    Vec2::new(content.position.x + from - data.scroll, baseline),
                    Vec2::new(to - from, line_height),
                ),
                self.theme_color(node, "selection_color").modulated(tint),
                0.0,
            );
        }

        painter.draw_text(
            Vec2::new(content.position.x - data.scroll, baseline),
            &shown,
            font_size,
            self.theme_color(node, "font_color").modulated(tint),
        );

        if focused && data.editable {
            let caret_x = painter.measure_text(prefix(data.caret), font_size).x;
            painter.fill_rect(
                Rect::new(
                    Vec2::new(content.position.x + caret_x - data.scroll, baseline),
                    Vec2::new(
                        select_max(self.theme_constant(node, "caret_width"), 1.0),
                        line_height,
                    ),
                ),
                self.theme_color(node, "caret_color").modulated(tint),
                0.0,
            );
        }

        painter.pop_clip();
    }

    /// Draws a tab container's bar and body.
    fn draw_tabs(&self, node: Handle, painter: &dyn Painter, current: usize) {
        let Some(control) = self.control(node) else {
            return;
        };
        let size = control.size;
        let tint = self.effective_modulate(node);
        let bar = self.tab_bar_height(node);
        let body = Rect::new(
            Vec2::new(0.0, bar),
            Vec2::new(size.x, select_max(size.y - bar, 0.0)),
        );
        self.theme_stylebox(node, "panel").draw(painter, body, tint);

        let font_size = self.theme_font_size(node, "font_size");
        let tabs = self.tab_rects(node);
        for (index, tab) in tabs.iter().enumerate() {
            let selected = index == current;
            let style = if selected {
                "tab_selected"
            } else {
                "tab_unselected"
            };
            self.theme_stylebox(node, style).draw(painter, *tab, tint);

            let color = if selected {
                self.theme_color(node, "font_selected_color")
            } else {
                self.theme_color(node, "font_unselected_color")
            };
            let content = self.theme_stylebox(node, style).content_rect(*tab);
            let title = self.tab_title(node, index);
            let measured = painter.measure_text(&title, font_size);
            painter.draw_text(
                Vec2::new(
                    content.position.x,
                    content.position.y + (content.size.y - measured.y) * 0.5,
                ),
                &title,
                font_size,
                color.modulated(tint),
            );
        }
    }

    /// Draws a popup menu.
    fn draw_menu(&self, node: Handle, painter: &dyn Painter) {
        let Some(control) = self.control(node) else {
            return;
        };
        let Kind::PopupMenu(data) = &control.kind else {
            return;
        };
        let size = control.size;
        let tint = self.effective_modulate(node);
        self.theme_stylebox(node, "panel")
            .draw(painter, Rect::new(Vec2::default(), size), tint);

        let font_size = self.theme_font_size(node, "font_size");
        let padding = self.theme_constant(node, "item_padding");
        let content = self
            .theme_stylebox(node, "panel")
            .content_rect(Rect::new(Vec2::default(), size));

        let mut y = content.position.y;
        for (index, item) in data.items.iter().enumerate() {
            let height = self.menu_item_height(node, item.separator);
            let row = Rect::new(
                Vec2::new(content.position.x, y),
                Vec2::new(content.size.x, height),
            );

            if item.separator {
                let middle = row.center().y;
                painter.draw_line(
                    Vec2::new(row.left() + padding, middle),
                    Vec2::new(row.right() - padding, middle),
                    self.theme_color(node, "separator_color").modulated(tint),
                    1.0,
                );
                y += height;
                continue;
            }

            if data.hovered == Some(index) && !item.disabled {
                self.theme_stylebox(node, "hover").draw(painter, row, tint);
            }

            let color = if item.disabled {
                self.theme_color(node, "font_disabled_color")
            } else {
                self.theme_color(node, "font_color")
            };
            let measured = painter.measure_text(&item.label, font_size);
            let text_y = y + (height - measured.y) * 0.5;
            painter.draw_text(
                Vec2::new(row.left() + padding, text_y),
                &item.label,
                font_size,
                color.modulated(tint),
            );

            if item.checkable && item.checked {
                let box_size = measured.y * 0.5;
                painter.fill_rect(
                    Rect::new(
                        Vec2::new(row.right() - padding - box_size, text_y + box_size * 0.5),
                        Vec2::new(box_size, box_size),
                    ),
                    self.theme_color(node, "check_color").modulated(tint),
                    2.0,
                );
            } else if !item.shortcut.is_empty() {
                let shortcut = painter.measure_text(&item.shortcut, font_size);
                painter.draw_text(
                    Vec2::new(row.right() - padding - shortcut.x, text_y),
                    &item.shortcut,
                    font_size,
                    self.theme_color(node, "font_shortcut_color")
                        .modulated(tint),
                );
            }
            y += height;
        }
    }

    /// Draws a control and its children that are not top level, translating by
    /// each position as it descends.
    fn paint(&self, painter: &dyn Painter, node: Handle, origin: Vec2) {
        let Some(control) = self.control(node) else {
            return;
        };
        if !control.visible {
            return;
        }
        let position = origin + control.position;
        painter.push_offset(control.position);
        if control.clip_contents {
            painter.push_clip(Rect::new(position, control.size));
        }
        self.draw_control(node, painter);
        for child in &control.children {
            if self
                .control(*child)
                .is_some_and(|entry| !entry.kind.is_top_level())
            {
                self.paint(painter, *child, position);
            }
        }
        if control.clip_contents {
            painter.pop_clip();
        }
        painter.pop_offset();
    }

    /// Draws an interface: the tree, then the open popups above it.
    pub fn draw_ui(&self, ui: Handle) {
        let Some(state) = self.uis.get(ui) else {
            return;
        };
        let painter = std::sync::Arc::clone(&state.painter);
        if let Some(list) = &state.list {
            list.begin(state.viewport);
        }
        self.paint(painter.as_ref(), state.root, Vec2::default());
        for popup in &state.popups {
            self.paint(painter.as_ref(), *popup, Vec2::default());
        }
    }
}
