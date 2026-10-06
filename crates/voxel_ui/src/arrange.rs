//! Where controls go: anchors and offsets, minimum sizes, and the containers
//! that place their children.

use voxel_math::{clamp, select_max, select_min};
use voxel_slot::Handle;

use crate::event::NoteKind;
use crate::flags::{GrowDirection, PresetAnchors, Side, SizeFlags, preset_anchors};
use crate::geometry::{Margins, Rect, Vec2};
use crate::kind::Kind;
use crate::world::World;

/// The height of a separator row in a menu.
const SEPARATOR_HEIGHT: f32 = 9.0;

impl World {
    /// Marks a control's minimum size stale, and every ancestor's, and queues a
    /// layout.
    pub fn update_minimum_size(&mut self, node: Handle) {
        let mut current = Some(node);
        while let Some(id) = current {
            let Some(control) = self.control_mut(id) else {
                break;
            };
            control.minimum_valid = false;
            current = control.parent;
        }
        self.queue_layout(node);
    }

    /// Marks only this control's minimum size stale.
    pub fn invalidate_minimum_size(&mut self, node: Handle) {
        if let Some(control) = self.control_mut(node) {
            control.minimum_valid = false;
        }
    }

    /// The larger of a control's custom and intrinsic minimum sizes, cached
    /// until it is invalidated.
    pub fn combined_minimum(&mut self, node: Handle) -> Vec2 {
        let Some(control) = self.control(node) else {
            return Vec2::default();
        };
        if control.minimum_valid {
            return control.minimum_cache;
        }
        let custom = control.custom_minimum;
        let intrinsic = self.intrinsic_minimum(node);
        let combined = custom.max(intrinsic);
        if let Some(control) = self.control_mut(node) {
            control.minimum_cache = combined;
            control.minimum_valid = true;
        }
        combined
    }

    /// The children a container places: visible and not top level.
    pub fn sortable_children(&self, node: Handle) -> Vec<Handle> {
        let Some(control) = self.control(node) else {
            return Vec::new();
        };
        control
            .children
            .iter()
            .copied()
            .filter(|child| {
                self.control(*child)
                    .is_some_and(|entry| entry.visible && !entry.kind.is_top_level())
            })
            .collect()
    }

    /// The largest minimum size among the children a container places.
    fn largest_child_minimum(&mut self, node: Handle) -> Vec2 {
        let mut result = Vec2::default();
        for child in self.sortable_children(node) {
            result = result.max(self.combined_minimum(child));
        }
        result
    }

    /// The size a control needs to show what it holds, before its custom
    /// minimum is applied.
    fn intrinsic_minimum(&mut self, node: Handle) -> Vec2 {
        let Some(control) = self.control(node) else {
            return Vec2::default();
        };
        match &control.kind {
            Kind::Control | Kind::Panel => Vec2::default(),
            Kind::Label(_) => self.label_minimum(node),
            Kind::TextureRect(data) => match data.stretch {
                crate::flags::StretchMode::Keep | crate::flags::StretchMode::KeepCentered => {
                    data.texture_size
                }
                _ => Vec2::default(),
            },
            Kind::Button(_) => self.button_minimum(node),
            Kind::CheckBox(_) => self.check_box_minimum(node),
            Kind::ProgressBar(_) => self.progress_minimum(node),
            Kind::Slider(data) => {
                let grabber = self.theme_constant(node, "grabber_size");
                if data.vertical {
                    Vec2::new(grabber, grabber * 2.0)
                } else {
                    Vec2::new(grabber * 2.0, grabber)
                }
            }
            Kind::ScrollBar(data) => {
                let thickness = self.theme_constant(node, "thickness");
                if data.vertical {
                    Vec2::new(thickness, thickness * 2.0)
                } else {
                    Vec2::new(thickness * 2.0, thickness)
                }
            }
            Kind::LineEdit(_) => {
                let font_size = self.theme_font_size(node, "font_size");
                let line = Vec2::new(
                    self.theme_constant(node, "minimum_width"),
                    self.painter_of(node).metrics(font_size).line_height,
                );
                line + self.theme_stylebox(node, "normal").content_margins.size()
            }
            Kind::Box(data) => {
                let vertical = data.vertical;
                self.box_minimum(node, vertical)
            }
            Kind::Margin => self.largest_child_minimum(node) + self.margins(node).size(),
            Kind::Center => self.largest_child_minimum(node),
            Kind::PanelContainer => {
                self.largest_child_minimum(node)
                    + self.theme_stylebox(node, "panel").content_margins.size()
            }
            Kind::Grid(_) => self.grid_minimum(node),
            Kind::Scroll(data) => {
                let (horizontal, vertical) = (data.horizontal_enabled, data.vertical_enabled);
                match self.scroll_content(node) {
                    None => Vec2::default(),
                    Some(child) => {
                        let minimum = self.combined_minimum(child);
                        Vec2::new(
                            if horizontal { 0.0 } else { minimum.x },
                            if vertical { 0.0 } else { minimum.y },
                        )
                    }
                }
            }
            Kind::Tabs(_) => self.tabs_minimum(node),
            Kind::Popup(_) => {
                self.largest_child_minimum(node)
                    + self.theme_stylebox(node, "panel").content_margins.size()
            }
            Kind::PopupMenu(_) => self.menu_minimum(node),
        }
    }

    /// The lines of a label's text.
    fn label_lines(&self, node: Handle) -> Vec<Vec<u8>> {
        match self.control(node).map(|control| &control.kind) {
            Some(Kind::Label(data)) => data
                .text
                .split(|byte| *byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The size of a label's text.
    fn label_minimum(&self, node: Handle) -> Vec2 {
        let font_size = self.theme_font_size(node, "font_size");
        let spacing = self.theme_constant(node, "line_spacing");
        let painter = self.painter_of(node);
        let lines = self.label_lines(node);
        let mut result = Vec2::default();
        for (index, line) in lines.iter().enumerate() {
            let measured = painter.measure_text(line, font_size);
            result.x = select_max(result.x, measured.x);
            result.y += measured.y;
            if index + 1 < lines.len() {
                result.y += spacing;
            }
        }
        result
    }

    /// The size of a button's label and icon inside its padding.
    fn button_minimum(&self, node: Handle) -> Vec2 {
        let Some(Kind::Button(data)) = self.control(node).map(|control| &control.kind) else {
            return Vec2::default();
        };
        let font_size = self.theme_font_size(node, "font_size");
        let measured = self.painter_of(node).measure_text(&data.text, font_size);
        let mut content = measured;
        if data.icon != 0 {
            content.x += data.icon_size.x;
            content.y = select_max(content.y, data.icon_size.y);
            if !data.text.is_empty() {
                content.x += self.theme_constant(node, "h_separation");
            }
        }
        content + self.theme_stylebox(node, "normal").content_margins.size()
    }

    /// The size of a check box's box and label inside its padding.
    fn check_box_minimum(&self, node: Handle) -> Vec2 {
        let Some(Kind::CheckBox(data)) = self.control(node).map(|control| &control.kind) else {
            return Vec2::default();
        };
        let font_size = self.theme_font_size(node, "font_size");
        let box_size = self.theme_constant(node, "box_size");
        let measured = self.painter_of(node).measure_text(&data.text, font_size);
        let mut content = Vec2::new(box_size, select_max(box_size, measured.y));
        if !data.text.is_empty() {
            content.x += self.theme_constant(node, "h_separation") + measured.x;
        }
        content + self.theme_stylebox(node, "normal").content_margins.size()
    }

    /// The size of a progress bar.
    fn progress_minimum(&self, node: Handle) -> Vec2 {
        let Some(Kind::ProgressBar(data)) = self.control(node).map(|control| &control.kind) else {
            return Vec2::default();
        };
        let mut result = self.theme_stylebox(node, "background").minimum_size();
        result.y = select_max(result.y, self.theme_constant(node, "minimum_height"));
        if data.show_percentage {
            let font_size = self.theme_font_size(node, "font_size");
            result.y = select_max(
                result.y,
                self.painter_of(node).metrics(font_size).line_height,
            );
        }
        result
    }

    /// The margins a margin container insets its children by.
    fn margins(&self, node: Handle) -> Margins {
        Margins::new(
            self.theme_constant(node, "margin_left"),
            self.theme_constant(node, "margin_top"),
            self.theme_constant(node, "margin_right"),
            self.theme_constant(node, "margin_bottom"),
        )
    }

    /// The size of a row or column of children.
    fn box_minimum(&mut self, node: Handle, vertical: bool) -> Vec2 {
        let entries = self.sortable_children(node);
        let separation = self.theme_constant(node, "separation");
        let mut result = Vec2::default();
        for (index, child) in entries.iter().enumerate() {
            let minimum = self.combined_minimum(*child);
            if vertical {
                result.x = select_max(result.x, minimum.x);
                result.y += minimum.y;
                if index + 1 < entries.len() {
                    result.y += separation;
                }
            } else {
                result.y = select_max(result.y, minimum.y);
                result.x += minimum.x;
                if index + 1 < entries.len() {
                    result.x += separation;
                }
            }
        }
        result
    }

    /// The widest of each column and the tallest of each row of a grid.
    fn grid_metrics(&mut self, node: Handle) -> (Vec<f32>, Vec<f32>) {
        let columns = match self.control(node).map(|control| &control.kind) {
            Some(Kind::Grid(columns)) => (*columns).max(1) as usize,
            _ => 1,
        };
        let entries = self.sortable_children(node);
        let mut widths = vec![0.0_f32; columns];
        let mut heights: Vec<f32> = Vec::new();
        for (index, child) in entries.iter().enumerate() {
            let column = index % columns;
            let row = index / columns;
            if heights.len() <= row {
                heights.push(0.0);
            }
            let minimum = self.combined_minimum(*child);
            if let Some(width) = widths.get_mut(column) {
                *width = select_max(*width, minimum.x);
            }
            if let Some(height) = heights.get_mut(row) {
                *height = select_max(*height, minimum.y);
            }
        }
        (widths, heights)
    }

    /// The size of a grid.
    fn grid_minimum(&mut self, node: Handle) -> Vec2 {
        let (widths, heights) = self.grid_metrics(node);
        let horizontal = self.theme_constant(node, "h_separation");
        let vertical = self.theme_constant(node, "v_separation");
        let mut result = Vec2::default();
        for width in &widths {
            result.x += *width;
        }
        for height in &heights {
            result.y += *height;
        }
        if !widths.is_empty() {
            result.x += horizontal * (widths.len() - 1) as f32;
        }
        if !heights.is_empty() {
            result.y += vertical * (heights.len() - 1) as f32;
        }
        result
    }

    /// The child a scroll container scrolls: the first visible child that is
    /// not one of its bars and not top level.
    pub fn scroll_content(&self, node: Handle) -> Option<Handle> {
        let control = self.control(node)?;
        let Kind::Scroll(data) = &control.kind else {
            return None;
        };
        control.children.iter().copied().find(|child| {
            Some(*child) != data.horizontal_bar
                && Some(*child) != data.vertical_bar
                && self
                    .control(*child)
                    .is_some_and(|entry| entry.visible && !entry.kind.is_top_level())
        })
    }

    /// How many children of a tab container are tabs.
    pub fn tab_count(&self, node: Handle) -> usize {
        self.control(node).map_or(0, |control| {
            control
                .children
                .iter()
                .filter(|child| {
                    self.control(**child)
                        .is_some_and(|entry| !entry.kind.is_top_level())
                })
                .count()
        })
    }

    /// The title of a tab.
    pub fn tab_title(&self, node: Handle, index: usize) -> Vec<u8> {
        match self.control(node).map(|control| &control.kind) {
            Some(Kind::Tabs(data)) => data.titles.get(index).cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The height of a tab bar.
    pub fn tab_bar_height(&self, node: Handle) -> f32 {
        let font_size = self.theme_font_size(node, "font_size");
        let content = self.theme_stylebox(node, "tab_selected").content_margins;
        self.painter_of(node).metrics(font_size).line_height + content.size().y
    }

    /// The rectangle of each tab in the bar.
    pub fn tab_rects(&self, node: Handle) -> Vec<Rect> {
        let font_size = self.theme_font_size(node, "font_size");
        let separation = self.theme_constant(node, "h_separation");
        let content = self.theme_stylebox(node, "tab_selected").content_margins;
        let height = self.tab_bar_height(node);
        let painter = self.painter_of(node);
        let mut result = Vec::new();
        let mut x = 0.0_f32;
        for index in 0..self.tab_count(node) {
            let width = painter
                .measure_text(&self.tab_title(node, index), font_size)
                .x
                + content.size().x;
            result.push(Rect::new(Vec2::new(x, 0.0), Vec2::new(width, height)));
            x += width + separation;
        }
        result
    }

    /// The size of a tab container: its largest child and panel beside the bar.
    fn tabs_minimum(&mut self, node: Handle) -> Vec2 {
        let mut content = self.largest_child_minimum(node);
        content = content + self.theme_stylebox(node, "panel").content_margins.size();
        let mut bar_width = 0.0_f32;
        for tab in self.tab_rects(node) {
            bar_width = select_max(bar_width, tab.right());
        }
        Vec2::new(
            select_max(content.x, bar_width),
            content.y + self.tab_bar_height(node),
        )
    }

    /// The height of one row of a menu.
    pub fn menu_item_height(&self, node: Handle, separator: bool) -> f32 {
        if separator {
            return SEPARATOR_HEIGHT;
        }
        let font_size = self.theme_font_size(node, "font_size");
        self.painter_of(node).metrics(font_size).line_height
            + self.theme_constant(node, "v_separation")
    }

    /// The size of a menu.
    fn menu_minimum(&self, node: Handle) -> Vec2 {
        let Some(Kind::PopupMenu(data)) = self.control(node).map(|control| &control.kind) else {
            return Vec2::default();
        };
        let font_size = self.theme_font_size(node, "font_size");
        let separation = self.theme_constant(node, "h_separation");
        let padding = self.theme_constant(node, "item_padding");
        let painter = self.painter_of(node);
        let mut content = Vec2::default();
        for item in &data.items {
            content.y += self.menu_item_height(node, item.separator);
            if item.separator {
                continue;
            }
            let mut width = painter.measure_text(&item.label, font_size).x;
            if !item.shortcut.is_empty() {
                width += separation + painter.measure_text(&item.shortcut, font_size).x;
            }
            if item.checkable {
                width += separation;
            }
            content.x = select_max(content.x, width + padding * 2.0);
        }
        content + self.theme_stylebox(node, "panel").content_margins.size()
    }

    /// Positions the children of a control: a container places them itself,
    /// any other control by their anchors.
    pub fn layout_children(&mut self, node: Handle) {
        let Some(control) = self.control(node) else {
            return;
        };
        if !control.kind.is_container() {
            let size = control.size;
            let children = control.children.clone();
            for child in children {
                self.apply_anchors(child, size);
            }
            return;
        }
        self.sort_children(node);
    }

    /// Fits a child into a slot of its container by its size flags.
    pub fn fit_child_in_rect(&mut self, child: Handle, rect: Rect) {
        let minimum = self.combined_minimum(child);
        let Some(control) = self.control(child) else {
            return;
        };
        let (h_flags, v_flags) = (control.h_flags, control.v_flags);
        let mut target = rect;

        if !h_flags.has(SizeFlags::FILL) {
            let width = select_min(select_max(minimum.x, 0.0), rect.size.x);
            target.size.x = select_max(width, minimum.x);
            if h_flags.has(SizeFlags::SHRINK_END) {
                target.position.x += rect.size.x - target.size.x;
            } else if h_flags.has(SizeFlags::SHRINK_CENTER) {
                target.position.x += (rect.size.x - target.size.x) * 0.5;
            }
        }
        if !v_flags.has(SizeFlags::FILL) {
            let height = select_min(select_max(minimum.y, 0.0), rect.size.y);
            target.size.y = select_max(height, minimum.y);
            if v_flags.has(SizeFlags::SHRINK_END) {
                target.position.y += rect.size.y - target.size.y;
            } else if v_flags.has(SizeFlags::SHRINK_CENTER) {
                target.position.y += (rect.size.y - target.size.y) * 0.5;
            }
        }
        self.set_rect(child, target);
    }

    /// Places the children of a container.
    fn sort_children(&mut self, node: Handle) {
        let Some(control) = self.control(node) else {
            return;
        };
        let size = control.size;
        match &control.kind {
            Kind::Box(data) => {
                let vertical = data.vertical;
                self.sort_box(node, vertical);
            }
            Kind::Margin => {
                let margin = self.margins(node);
                let slot = Rect::new(
                    Vec2::new(margin.left, margin.top),
                    (size - margin.size()).max(Vec2::default()),
                );
                for child in self.sortable_children(node) {
                    self.fit_child_in_rect(child, slot);
                }
            }
            Kind::Center => {
                for child in self.sortable_children(node) {
                    let minimum = self.combined_minimum(child);
                    let position = (size - minimum) * 0.5;
                    self.set_rect(child, Rect::new(position, minimum));
                }
            }
            Kind::PanelContainer | Kind::Popup(_) | Kind::PopupMenu(_) => {
                let slot = self
                    .theme_stylebox(node, "panel")
                    .content_rect(Rect::new(Vec2::default(), size));
                for child in self.sortable_children(node) {
                    self.fit_child_in_rect(child, slot);
                }
            }
            Kind::Grid(_) => self.sort_grid(node),
            Kind::Scroll(_) => self.sort_scroll(node),
            Kind::Tabs(_) => self.sort_tabs(node),
            _ => {}
        }
    }

    /// Places the children of a row or column.
    fn sort_box(&mut self, node: Handle, vertical: bool) {
        let entries = self.sortable_children(node);
        if entries.is_empty() {
            return;
        }
        let Some(size) = self.control(node).map(|control| control.size) else {
            return;
        };
        let separation = self.theme_constant(node, "separation");
        let extent = if vertical { size.y } else { size.x };
        let cross = if vertical { size.x } else { size.y };

        let mut used = separation * (entries.len() - 1) as f32;
        let mut total_ratio = 0.0_f32;
        for child in &entries {
            let minimum = self.combined_minimum(*child);
            used += if vertical { minimum.y } else { minimum.x };
            let Some(control) = self.control(*child) else {
                continue;
            };
            let flags = if vertical {
                control.v_flags
            } else {
                control.h_flags
            };
            if flags.has(SizeFlags::EXPAND) {
                total_ratio += control.stretch_ratio;
            }
        }

        let remaining = select_max(extent - used, 0.0);
        let mut cursor = 0.0_f32;
        for (index, child) in entries.iter().enumerate() {
            let minimum = self.combined_minimum(*child);
            let mut length = if vertical { minimum.y } else { minimum.x };
            let Some(control) = self.control(*child) else {
                continue;
            };
            let flags = if vertical {
                control.v_flags
            } else {
                control.h_flags
            };
            if flags.has(SizeFlags::EXPAND) && total_ratio > 0.0 {
                length += remaining * (control.stretch_ratio / total_ratio);
            }
            let slot = if vertical {
                Rect::new(Vec2::new(0.0, cursor), Vec2::new(cross, length))
            } else {
                Rect::new(Vec2::new(cursor, 0.0), Vec2::new(length, cross))
            };
            self.fit_child_in_rect(*child, slot);
            cursor += length;
            if index + 1 < entries.len() {
                cursor += separation;
            }
        }
    }

    /// Places the children of a grid.
    fn sort_grid(&mut self, node: Handle) {
        let entries = self.sortable_children(node);
        if entries.is_empty() {
            return;
        }
        let columns = match self.control(node).map(|control| &control.kind) {
            Some(Kind::Grid(columns)) => (*columns).max(1) as usize,
            _ => 1,
        };
        let (mut widths, mut heights) = self.grid_metrics(node);
        let horizontal = self.theme_constant(node, "h_separation");
        let vertical = self.theme_constant(node, "v_separation");

        let minimum = self.grid_minimum(node);
        let Some(size) = self.control(node).map(|control| control.size) else {
            return;
        };
        let extra = (size - minimum).max(Vec2::default());
        if !widths.is_empty() && extra.x > 0.0 {
            let share = extra.x / widths.len() as f32;
            for width in &mut widths {
                *width += share;
            }
        }
        if !heights.is_empty() && extra.y > 0.0 {
            let share = extra.y / heights.len() as f32;
            for height in &mut heights {
                *height += share;
            }
        }

        for (index, child) in entries.iter().enumerate() {
            let column = index % columns;
            let row = index / columns;
            let mut x = 0.0_f32;
            for width in widths.iter().take(column) {
                x += *width + horizontal;
            }
            let mut y = 0.0_f32;
            for height in heights.iter().take(row) {
                y += *height + vertical;
            }
            let slot = Rect::new(
                Vec2::new(x, y),
                Vec2::new(
                    widths.get(column).copied().unwrap_or(0.0),
                    heights.get(row).copied().unwrap_or(0.0),
                ),
            );
            self.fit_child_in_rect(*child, slot);
        }
    }

    /// Places the content of a scroll container and shows the bars it needs.
    fn sort_scroll(&mut self, node: Handle) {
        let Some(control) = self.control(node) else {
            return;
        };
        let Kind::Scroll(data) = &control.kind else {
            return;
        };
        let (horizontal_bar, vertical_bar) = (data.horizontal_bar, data.vertical_bar);
        let (horizontal_enabled, vertical_enabled) =
            (data.horizontal_enabled, data.vertical_enabled);
        let size = control.size;
        let (Some(horizontal_bar), Some(vertical_bar)) = (horizontal_bar, vertical_bar) else {
            return;
        };
        let content = self.scroll_content(node);
        let thickness = self.combined_minimum(vertical_bar).x;

        let Some(child) = content else {
            self.set_visible(horizontal_bar, false);
            self.set_visible(vertical_bar, false);
            return;
        };

        let minimum = self.combined_minimum(child);
        let mut viewport = size;

        let needs_vertical = vertical_enabled && minimum.y > viewport.y - 0.5;
        if needs_vertical {
            viewport.x -= thickness;
        }
        let needs_horizontal = horizontal_enabled && minimum.x > viewport.x - 0.5;
        if needs_horizontal {
            viewport.y -= thickness;
        }
        viewport = viewport.max(Vec2::default());

        self.set_visible(vertical_bar, needs_vertical);
        self.set_visible(horizontal_bar, needs_horizontal);

        self.range_set_minimum(vertical_bar, 0.0);
        self.range_set_maximum(vertical_bar, f64::from(select_max(minimum.y, viewport.y)));
        self.range_set_page(vertical_bar, f64::from(viewport.y));
        self.range_set_minimum(horizontal_bar, 0.0);
        self.range_set_maximum(horizontal_bar, f64::from(select_max(minimum.x, viewport.x)));
        self.range_set_page(horizontal_bar, f64::from(viewport.x));

        if needs_vertical {
            self.set_rect(
                vertical_bar,
                Rect::new(Vec2::new(viewport.x, 0.0), Vec2::new(thickness, viewport.y)),
            );
        }
        if needs_horizontal {
            self.set_rect(
                horizontal_bar,
                Rect::new(Vec2::new(0.0, viewport.y), Vec2::new(viewport.x, thickness)),
            );
        }

        let offset = self.scroll_offset(node);
        let extent = Vec2::new(
            if horizontal_enabled {
                select_max(minimum.x, viewport.x)
            } else {
                viewport.x
            },
            if vertical_enabled {
                select_max(minimum.y, viewport.y)
            } else {
                viewport.y
            },
        );
        self.set_rect(child, Rect::new(Vec2::new(-offset.x, -offset.y), extent));
    }

    /// How far a scroll container is scrolled.
    pub fn scroll_offset(&self, node: Handle) -> Vec2 {
        let Some(Kind::Scroll(data)) = self.control(node).map(|control| &control.kind) else {
            return Vec2::default();
        };
        let value = |bar: Option<Handle>| {
            bar.and_then(|bar| self.control(bar))
                .and_then(|control| control.kind.range())
                .map_or(0.0, |range| range.value as f32)
        };
        Vec2::new(value(data.horizontal_bar), value(data.vertical_bar))
    }

    /// Shows the current tab and places it below the bar.
    fn sort_tabs(&mut self, node: Handle) {
        let count = self.tab_count(node);
        if count == 0 {
            return;
        }
        let current = match self.control_mut(node).map(|control| &mut control.kind) {
            Some(Kind::Tabs(data)) => {
                data.current = data.current.min(count - 1);
                data.current
            }
            _ => return,
        };
        let tabs: Vec<Handle> = self
            .control(node)
            .map(|control| {
                control
                    .children
                    .iter()
                    .copied()
                    .filter(|child| {
                        self.control(*child)
                            .is_some_and(|entry| !entry.kind.is_top_level())
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (index, child) in tabs.iter().enumerate() {
            self.set_visible(*child, index == current);
        }

        let Some(size) = self.control(node).map(|control| control.size) else {
            return;
        };
        let bar = self.tab_bar_height(node);
        let body = Rect::new(
            Vec2::new(0.0, bar),
            Vec2::new(size.x, select_max(size.y - bar, 0.0)),
        );
        let slot = self.theme_stylebox(node, "panel").content_rect(body);
        if let Some(child) = tabs.get(current) {
            self.fit_child_in_rect(*child, slot);
        }
    }

    /// Shows or hides a control and its subtree; hiding drops hover and focus
    /// held inside it.
    pub fn set_visible(&mut self, node: Handle, visible: bool) {
        let Some(control) = self.control_mut(node) else {
            return;
        };
        if control.visible == visible {
            return;
        }
        control.visible = visible;
        if !visible && let Some(ui) = self.ui_of(node) {
            self.forget(ui, node);
        }
        self.update_minimum_size(node);
    }

    /// Sets one anchor, clamped to zero and one.
    pub fn set_anchor(&mut self, node: Handle, side: Side, value: f32, keep_offset: bool) {
        let index = side.index();
        let Some(control) = self.control(node) else {
            return;
        };
        let parent_size = control
            .parent
            .and_then(|parent| self.control(parent))
            .map(|parent| parent.size);
        let previous = control.anchor[index];
        let anchor = clamp(value, 0.0, 1.0);
        if let Some(control) = self.control_mut(node) {
            control.anchor[index] = anchor;
            if keep_offset && let Some(parent_size) = parent_size {
                let area = if index.is_multiple_of(2) {
                    parent_size.x
                } else {
                    parent_size.y
                };
                control.offset[index] -= (anchor - previous) * area;
            }
        }
        self.queue_layout(node);
    }

    /// Sets the distance of one edge from its anchor.
    pub fn set_offset(&mut self, node: Handle, side: Side, value: f32) {
        if let Some(control) = self.control_mut(node) {
            control.offset[side.index()] = value;
        }
        self.queue_layout(node);
    }

    /// Sets all four anchors from a preset.
    pub fn set_anchors_preset(&mut self, node: Handle, preset: u32, keep_offsets: bool) {
        let anchors = preset_anchors(preset);
        self.set_anchor(node, Side::Left, anchors.left, keep_offsets);
        self.set_anchor(node, Side::Top, anchors.top, keep_offsets);
        self.set_anchor(node, Side::Right, anchors.right, keep_offsets);
        self.set_anchor(node, Side::Bottom, anchors.bottom, keep_offsets);
    }

    /// Sets all four offsets so the control fits a preset at its current or
    /// minimum size.
    pub fn set_offsets_preset(&mut self, node: Handle, preset: u32, margin: f32) {
        let PresetAnchors {
            left,
            top,
            right,
            bottom,
        } = preset_anchors(preset);
        let minimum = self.combined_minimum(node);
        let Some(control) = self.control_mut(node) else {
            return;
        };
        let target = control.size.max(minimum);
        let stretch_h = left != right;
        let stretch_v = top != bottom;

        if stretch_h {
            control.offset[0] = margin;
            control.offset[2] = -margin;
        } else if left == 0.0 {
            control.offset[0] = margin;
            control.offset[2] = margin + target.x;
        } else if left == 1.0 {
            control.offset[0] = -margin - target.x;
            control.offset[2] = -margin;
        } else {
            control.offset[0] = -target.x * 0.5;
            control.offset[2] = target.x * 0.5;
        }

        if stretch_v {
            control.offset[1] = margin;
            control.offset[3] = -margin;
        } else if top == 0.0 {
            control.offset[1] = margin;
            control.offset[3] = margin + target.y;
        } else if top == 1.0 {
            control.offset[1] = -margin - target.y;
            control.offset[3] = -margin;
        } else {
            control.offset[1] = -target.y * 0.5;
            control.offset[3] = target.y * 0.5;
        }
        self.queue_layout(node);
    }

    /// Moves a control, shifting both edge offsets.
    pub fn set_position(&mut self, node: Handle, position: Vec2) {
        if let Some(control) = self.control_mut(node) {
            let delta = position - control.position;
            control.offset[0] += delta.x;
            control.offset[1] += delta.y;
            control.offset[2] += delta.x;
            control.offset[3] += delta.y;
            control.position = position;
        }
        self.queue_layout(node);
    }

    /// Resizes a control, not below its minimum size.
    pub fn set_size(&mut self, node: Handle, size: Vec2) {
        let minimum = self.combined_minimum(node);
        let target = size.max(minimum);
        let mut changed = false;
        if let Some(control) = self.control_mut(node) {
            control.offset[2] = control.offset[0] + target.x;
            control.offset[3] = control.offset[1] + target.y;
            if control.size != target {
                control.size = target;
                changed = true;
            }
        }
        if changed {
            self.resized(node);
        }
        self.queue_layout(node);
    }

    /// Sets position and size, not below the minimum size, without queuing a
    /// layout.
    pub fn set_rect(&mut self, node: Handle, rect: Rect) {
        let minimum = self.combined_minimum(node);
        let target = rect.size.max(minimum);
        let mut changed = false;
        if let Some(control) = self.control_mut(node) {
            control.position = rect.position;
            control.offset[0] = rect.position.x;
            control.offset[1] = rect.position.y;
            control.offset[2] = rect.position.x + target.x;
            control.offset[3] = rect.position.y + target.y;
            if control.size != target {
                control.size = target;
                changed = true;
            }
        }
        if changed {
            self.resized(node);
        }
    }

    /// Computes a control's position and size from its anchors and offsets in
    /// a parent area.
    pub fn apply_anchors(&mut self, node: Handle, parent_size: Vec2) {
        let minimum = self.combined_minimum(node);
        let Some(control) = self.control_mut(node) else {
            return;
        };
        let mut edges = [0.0_f32; 4];
        for (index, edge) in edges.iter_mut().enumerate() {
            let area = if index % 2 == 0 {
                parent_size.x
            } else {
                parent_size.y
            };
            *edge = control.offset[index] + control.anchor[index] * area;
        }
        let mut new_position = Vec2::new(edges[0], edges[1]);
        let mut new_size = Vec2::new(edges[2] - edges[0], edges[3] - edges[1]);

        if minimum.x > new_size.x {
            if control.h_grow == GrowDirection::Begin {
                new_position.x += new_size.x - minimum.x;
            } else if control.h_grow == GrowDirection::Both {
                new_position.x += (new_size.x - minimum.x) * 0.5;
            }
            new_size.x = minimum.x;
        }
        if minimum.y > new_size.y {
            if control.v_grow == GrowDirection::Begin {
                new_position.y += new_size.y - minimum.y;
            } else if control.v_grow == GrowDirection::Both {
                new_position.y += (new_size.y - minimum.y) * 0.5;
            }
            new_size.y = minimum.y;
        }

        control.position = new_position;
        let changed = control.size != new_size;
        if changed {
            control.size = new_size;
        }
        if changed {
            self.resized(node);
        }
    }

    /// Reacts to a control changing size.
    fn resized(&mut self, node: Handle) {
        if matches!(
            self.control(node).map(|control| &control.kind),
            Some(Kind::LineEdit(_))
        ) {
            self.line_edit_update_scroll(node);
        }
        self.note_plain(node, NoteKind::Resized);
    }

    /// Lays out a control and its visible descendants.
    pub fn layout(&mut self, node: Handle) {
        self.layout_children(node);
        let children = self
            .control(node)
            .map(|control| control.children.clone())
            .unwrap_or_default();
        for child in children {
            if self.control(child).is_some_and(|entry| entry.visible) {
                self.layout(child);
            }
        }
    }
}
