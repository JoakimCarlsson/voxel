//! Properties by name: the vocabulary `.ui` documents and code share to set up
//! a control, applied one at a time or as a whole record the way the engine
//! realises an authored component.

use voxel_slot::Handle;

use crate::flags::{
    FillMode, FocusMode, GrowDirection, HorizontalAlignment, MouseFilter, Side, SizeFlags,
    VerticalAlignment,
};
use crate::geometry::{Color, Vec2};
use crate::kind::Kind;
use crate::world::World;

/// A property value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A number; booleans are zero and one.
    Number(f64),
    /// Text; enumerations are their keys.
    Text(Vec<u8>),
    /// A colour.
    Color(Color),
    /// A list of texts.
    List(Vec<Vec<u8>>),
}

/// The properties of a record, in the order they were written.
pub type Properties = Vec<(String, Value)>;

/// The anchor presets by key, in the order of the preset codes.
const PRESETS: [&str; 16] = [
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
    "center_left",
    "center_top",
    "center_right",
    "center_bottom",
    "center",
    "left_wide",
    "top_wide",
    "right_wide",
    "bottom_wide",
    "vcenter_wide",
    "hcenter_wide",
    "full_rect",
];

/// The kind code a component type key stands for, and whether it runs down.
pub fn kind_for_component(key: &str) -> Option<(u32, bool)> {
    Some(match key {
        "voxel.ui_panel" => (1, false),
        "voxel.ui_label" => (2, false),
        "voxel.ui_progress_bar" => (6, false),
        "voxel.ui_slider" => (7, false),
        "voxel.ui_button" => (4, false),
        "voxel.ui_check_box" => (5, false),
        "voxel.ui_line_edit" => (9, false),
        "voxel.ui_box_container" => (10, true),
        "voxel.ui_margin_container" => (13, false),
        "voxel.ui_center_container" => (14, false),
        "voxel.ui_panel_container" => (15, false),
        "voxel.ui_grid_container" => (16, false),
        "voxel.ui_scroll_container" => (17, false),
        "voxel.ui_tab_container" => (18, false),
        _ => return None,
    })
}

/// The size flags a sizing key stands for.
fn size_flags_from(key: &[u8]) -> SizeFlags {
    match key {
        b"expand_fill" => SizeFlags(SizeFlags::FILL.0 | SizeFlags::EXPAND.0),
        b"shrink_center" => SizeFlags::SHRINK_CENTER,
        b"shrink_end" => SizeFlags::SHRINK_END,
        b"shrink_begin" => SizeFlags::NONE,
        _ => SizeFlags::FILL,
    }
}

/// The mouse filter a key stands for.
fn mouse_filter_from(key: &[u8]) -> MouseFilter {
    match key {
        b"pass" => MouseFilter::Pass,
        b"ignore" => MouseFilter::Ignore,
        _ => MouseFilter::Stop,
    }
}

/// The focus mode a key stands for.
fn focus_mode_from(key: &[u8]) -> FocusMode {
    match key {
        b"click" => FocusMode::Click,
        b"all" => FocusMode::All,
        _ => FocusMode::None,
    }
}

/// The horizontal alignment a key stands for.
fn horizontal_from(key: &[u8]) -> HorizontalAlignment {
    match key {
        b"center" => HorizontalAlignment::Center,
        b"right" => HorizontalAlignment::Right,
        _ => HorizontalAlignment::Left,
    }
}

/// The vertical alignment a key stands for.
fn vertical_from(key: &[u8]) -> VerticalAlignment {
    match key {
        b"center" => VerticalAlignment::Center,
        b"bottom" => VerticalAlignment::Bottom,
        _ => VerticalAlignment::Top,
    }
}

/// The fill mode a key stands for.
fn fill_mode_from(key: &[u8]) -> FillMode {
    match key {
        b"end_to_begin" => FillMode::EndToBegin,
        b"top_to_bottom" => FillMode::TopToBottom,
        b"bottom_to_top" => FillMode::BottomToTop,
        _ => FillMode::BeginToEnd,
    }
}

/// A value read as a number.
fn number_of(value: &Value) -> f64 {
    match value {
        Value::Number(number) => *number,
        _ => 0.0,
    }
}

/// A value read as text.
fn text_of(value: &Value) -> &[u8] {
    match value {
        Value::Text(text) => text,
        _ => &[],
    }
}

/// A value read as a colour.
fn color_of(value: &Value) -> Color {
    match value {
        Value::Color(color) => *color,
        _ => Color::default(),
    }
}

/// The properties of a record with the defaults an absent one falls back to.
struct Record<'a> {
    /// What the record holds.
    entries: &'a [(String, Value)],
}

impl Record<'_> {
    /// The value of a property, when the record has it.
    fn find(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(entry, _)| entry == key)
            .map(|(_, value)| value)
    }

    /// A number, or the fallback.
    fn number(&self, key: &str, fallback: f64) -> f64 {
        self.find(key).map_or(fallback, number_of)
    }

    /// A flag, or the fallback.
    fn flag(&self, key: &str, fallback: bool) -> bool {
        self.find(key)
            .map_or(fallback, |value| number_of(value) != 0.0)
    }

    /// Text, or the fallback.
    fn text(&self, key: &str, fallback: &'static str) -> Vec<u8> {
        self.find(key).map_or_else(
            || fallback.as_bytes().to_vec(),
            |value| text_of(value).to_vec(),
        )
    }

    /// A colour, or the fallback.
    fn color(&self, key: &str, fallback: Color) -> Color {
        self.find(key).map_or(fallback, color_of)
    }
}

impl World {
    /// Overrides the font size of a control when `size` is positive.
    fn override_font_size(&mut self, node: Handle, size: f32) {
        if size > 0.0 {
            if let Some(control) = self.control_mut(node) {
                control
                    .overrides
                    .font_sizes
                    .insert("font_size".to_owned(), size);
            }
            self.notify_theme_changed(node);
        }
    }

    /// Overrides a constant of a control.
    fn override_constant(&mut self, node: Handle, name: &str, value: f32) {
        if let Some(control) = self.control_mut(node) {
            control.overrides.constants.insert(name.to_owned(), value);
        }
        self.notify_theme_changed(node);
    }

    /// Sets the shared layout, visibility, input and modulate properties from a
    /// record.
    fn apply_layout(&mut self, node: Handle, record: &Record<'_>) {
        let preset = record.text("preset", "custom");
        let code = PRESETS.iter().position(|key| key.as_bytes() == preset);
        if let Some(code) = code {
            self.set_anchors_preset(node, code as u32, false);
        } else {
            self.set_anchor(
                node,
                Side::Left,
                record.number("anchor_left", 0.0) as f32,
                false,
            );
            self.set_anchor(
                node,
                Side::Top,
                record.number("anchor_top", 0.0) as f32,
                false,
            );
            self.set_anchor(
                node,
                Side::Right,
                record.number("anchor_right", 0.0) as f32,
                false,
            );
            self.set_anchor(
                node,
                Side::Bottom,
                record.number("anchor_bottom", 0.0) as f32,
                false,
            );
        }
        self.set_offset(node, Side::Left, record.number("offset_left", 0.0) as f32);
        self.set_offset(node, Side::Top, record.number("offset_top", 0.0) as f32);
        self.set_offset(node, Side::Right, record.number("offset_right", 0.0) as f32);
        self.set_offset(
            node,
            Side::Bottom,
            record.number("offset_bottom", 0.0) as f32,
        );
        let minimum = Vec2::new(
            record.number("min_width", 0.0) as f32,
            record.number("min_height", 0.0) as f32,
        );
        self.set_custom_minimum(node, minimum);
        let h_flags = size_flags_from(&record.text("h_size_flags", "fill"));
        let v_flags = size_flags_from(&record.text("v_size_flags", "fill"));
        if let Some(control) = self.control_mut(node) {
            control.h_flags = h_flags;
            control.v_flags = v_flags;
            control.stretch_ratio =
                voxel_math::select_max(record.number("stretch_ratio", 1.0) as f32, 0.0);
        }
        self.queue_layout(node);
        self.set_visible(node, record.flag("visible", true));
        let tint = record.color("modulate", Color::new(1.0, 1.0, 1.0, 1.0));
        if let Some(control) = self.control_mut(node) {
            control.clip_contents = record.flag("clip_contents", false);
            control.mouse_filter = mouse_filter_from(&record.text("mouse_filter", "stop"));
            control.focus_mode = focus_mode_from(&record.text("focus_mode", "none"));
            control.modulate =
                Color::new(tint.r, tint.g, tint.b, record.number("opacity", 1.0) as f32);
        }
        let mode = self.control(node).map(|control| control.focus_mode);
        if mode == Some(FocusMode::None) {
            self.release_focus(node);
        }
        let variation = String::from_utf8_lossy(&record.text("theme_type", "")).into_owned();
        if let Some(control) = self.control_mut(node) {
            control.variation = variation;
        }
        self.propagate_theme_changed(node);
    }

    /// Sets a control's custom minimum size.
    pub fn set_custom_minimum(&mut self, node: Handle, size: Vec2) {
        let Some(control) = self.control_mut(node) else {
            return;
        };
        if control.custom_minimum == size {
            return;
        }
        control.custom_minimum = size;
        self.update_minimum_size(node);
    }

    /// Sets the widget-specific properties of a component record.
    fn apply_widget(&mut self, node: Handle, key: &str, record: &Record<'_>) {
        let font_size = record.number("font_size", 0.0) as f32;
        match key {
            "voxel.ui_label" => {
                self.set_text(node, &record.text("text", ""));
                self.set_alignment(
                    node,
                    Some(horizontal_from(&record.text("align", "left"))),
                    Some(vertical_from(&record.text("valign", "top"))),
                );
                self.override_font_size(node, font_size);
                if record.flag("override_color", false) {
                    let color = record.color("color", Color::default());
                    if let Some(control) = self.control_mut(node) {
                        control.overrides.colors.insert(
                            "font_color".to_owned(),
                            Color::new(color.r, color.g, color.b, 1.0),
                        );
                    }
                    self.notify_theme_changed(node);
                }
            }
            "voxel.ui_progress_bar" => {
                self.range_set_minimum(node, record.number("minimum", 0.0));
                self.range_set_maximum(node, record.number("maximum", 100.0));
                self.range_set_value(node, record.number("value", 0.0));
                if let Some(Kind::ProgressBar(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.fill = fill_mode_from(&record.text("fill_mode", "begin_to_end"));
                    data.show_percentage = record.flag("show_percentage", true);
                }
                self.update_minimum_size(node);
            }
            "voxel.ui_slider" => {
                if let Some(Kind::Slider(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.vertical = record.flag("vertical", false);
                }
                self.update_minimum_size(node);
                self.range_set_minimum(node, record.number("minimum", 0.0));
                self.range_set_maximum(node, record.number("maximum", 100.0));
                self.range_set_step(node, record.number("step", 1.0));
                self.range_set_value(node, record.number("value", 0.0));
            }
            "voxel.ui_button" => {
                self.set_text(node, &record.text("text", ""));
                self.button_set_disabled(node, record.flag("disabled", false));
                self.button_set_toggle(node, record.flag("toggle_mode", false));
                self.button_set_pressed(node, record.flag("pressed", false));
                if let Some(Kind::Button(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.alignment = horizontal_from(&record.text("align", "center"));
                }
                self.override_font_size(node, font_size);
            }
            "voxel.ui_check_box" => {
                self.set_text(node, &record.text("text", ""));
                self.button_set_disabled(node, record.flag("disabled", false));
                self.button_set_pressed(node, record.flag("pressed", false));
                self.override_font_size(node, font_size);
            }
            "voxel.ui_line_edit" => {
                self.set_text(node, &record.text("text", ""));
                if let Some(Kind::LineEdit(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.placeholder = record.text("placeholder", "");
                    data.editable = record.flag("editable", true);
                    data.secret = record.flag("secret", false);
                    data.max_length = record.number("max_length", 0.0) as usize;
                }
                self.override_font_size(node, font_size);
            }
            "voxel.ui_box_container" => {
                self.set_vertical(node, record.flag("vertical", true));
                let separation = record.number("separation", -1.0) as f32;
                if separation >= 0.0 {
                    self.override_constant(node, "separation", separation);
                }
            }
            "voxel.ui_margin_container" => {
                for name in ["margin_left", "margin_top", "margin_right", "margin_bottom"] {
                    self.override_constant(node, name, record.number(name, 0.0) as f32);
                }
            }
            "voxel.ui_grid_container" => {
                self.set_columns(node, record.number("columns", 1.0) as u32);
                for name in ["h_separation", "v_separation"] {
                    self.override_constant(node, name, record.number(name, 0.0) as f32);
                }
            }
            "voxel.ui_scroll_container" => {
                if let Some(Kind::Scroll(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.horizontal_enabled = record.flag("horizontal", true);
                    data.vertical_enabled = record.flag("vertical", true);
                }
                self.queue_layout(node);
            }
            "voxel.ui_tab_container" => {
                if let Some(Value::List(titles)) = record.find("tabs") {
                    for (index, title) in titles.iter().enumerate() {
                        self.set_tab_title(node, index, title);
                    }
                }
                self.set_current_tab(node, record.number("current", 0.0) as usize);
            }
            _ => {}
        }
    }

    /// Applies an authored component record to a control: the shared layout
    /// properties, then those of the component type.
    pub fn apply_record(&mut self, node: Handle, component: &str, entries: &[(String, Value)]) {
        let record = Record { entries };
        self.apply_layout(node, &record);
        self.apply_widget(node, component, &record);
    }

    /// Sets the alignment of a label or button.
    pub fn set_alignment(
        &mut self,
        node: Handle,
        horizontal: Option<HorizontalAlignment>,
        vertical: Option<VerticalAlignment>,
    ) {
        let Some(control) = self.control_mut(node) else {
            return;
        };
        match &mut control.kind {
            Kind::Label(data) => {
                if let Some(horizontal) = horizontal {
                    data.horizontal = horizontal;
                }
                if let Some(vertical) = vertical {
                    data.vertical = vertical;
                }
            }
            Kind::Button(data) => {
                if let Some(horizontal) = horizontal {
                    data.alignment = horizontal;
                }
            }
            _ => {}
        }
    }

    /// Sets the direction of a slider or box and invalidates its size.
    pub fn set_vertical(&mut self, node: Handle, vertical: bool) {
        if let Some(control) = self.control_mut(node) {
            match &mut control.kind {
                Kind::Slider(data) => data.vertical = vertical,
                Kind::Box(data) => {
                    if data.vertical == vertical {
                        return;
                    }
                    data.vertical = vertical;
                }
                _ => return,
            }
        }
        self.update_minimum_size(node);
    }

    /// Sets a grid's column count, at least one.
    pub fn set_columns(&mut self, node: Handle, columns: u32) {
        if let Some(Kind::Grid(current)) = self.control_mut(node).map(|control| &mut control.kind) {
            let target = columns.max(1);
            if *current == target {
                return;
            }
            *current = target;
        }
        self.update_minimum_size(node);
    }

    /// Sets one property of a control by its key; false when the control has
    /// no such property.
    pub fn set_property(&mut self, node: Handle, key: &str, value: &Value) -> bool {
        let number = number_of(value);
        let text = text_of(value);
        match key {
            "preset" => {
                let code = PRESETS.iter().position(|entry| entry.as_bytes() == text);
                match code {
                    Some(code) => self.set_anchors_preset(node, code as u32, false),
                    None => return false,
                }
            }
            "anchor_left" => self.set_anchor(node, Side::Left, number as f32, false),
            "anchor_top" => self.set_anchor(node, Side::Top, number as f32, false),
            "anchor_right" => self.set_anchor(node, Side::Right, number as f32, false),
            "anchor_bottom" => self.set_anchor(node, Side::Bottom, number as f32, false),
            "offset_left" => self.set_offset(node, Side::Left, number as f32),
            "offset_top" => self.set_offset(node, Side::Top, number as f32),
            "offset_right" => self.set_offset(node, Side::Right, number as f32),
            "offset_bottom" => self.set_offset(node, Side::Bottom, number as f32),
            "min_width" | "min_height" => {
                let Some(current) = self.control(node).map(|control| control.custom_minimum) else {
                    return false;
                };
                let size = if key == "min_width" {
                    Vec2::new(number as f32, current.y)
                } else {
                    Vec2::new(current.x, number as f32)
                };
                self.set_custom_minimum(node, size);
            }
            "h_size_flags" | "v_size_flags" => {
                if let Some(control) = self.control_mut(node) {
                    if key == "h_size_flags" {
                        control.h_flags = size_flags_from(text);
                    } else {
                        control.v_flags = size_flags_from(text);
                    }
                }
                self.queue_layout(node);
            }
            "stretch_ratio" => {
                if let Some(control) = self.control_mut(node) {
                    control.stretch_ratio = voxel_math::select_max(number as f32, 0.0);
                }
                self.queue_layout(node);
            }
            "visible" => self.set_visible(node, number != 0.0),
            "clip_contents" => {
                if let Some(control) = self.control_mut(node) {
                    control.clip_contents = number != 0.0;
                }
            }
            "mouse_filter" => {
                if let Some(control) = self.control_mut(node) {
                    control.mouse_filter = mouse_filter_from(text);
                }
            }
            "focus_mode" => {
                let mode = focus_mode_from(text);
                if let Some(control) = self.control_mut(node) {
                    control.focus_mode = mode;
                }
                if mode == FocusMode::None {
                    self.release_focus(node);
                }
            }
            "modulate" => {
                let color = color_of(value);
                if let Some(control) = self.control_mut(node) {
                    control.modulate = Color::new(color.r, color.g, color.b, control.modulate.a);
                }
            }
            "opacity" => {
                if let Some(control) = self.control_mut(node) {
                    control.modulate = control.modulate.with_alpha(number as f32);
                }
            }
            "theme_type" => {
                if let Some(control) = self.control_mut(node) {
                    control.variation = String::from_utf8_lossy(text).into_owned();
                }
                self.propagate_theme_changed(node);
            }
            "text" => self.set_text(node, text),
            "align" => self.set_alignment(node, Some(horizontal_from(text)), None),
            "valign" => self.set_alignment(node, None, Some(vertical_from(text))),
            "font_size" => self.override_font_size(node, number as f32),
            "color" => {
                let color = color_of(value);
                if let Some(control) = self.control_mut(node) {
                    control.overrides.colors.insert(
                        "font_color".to_owned(),
                        Color::new(color.r, color.g, color.b, 1.0),
                    );
                }
                self.notify_theme_changed(node);
            }
            "minimum" => self.range_set_minimum(node, number),
            "maximum" => self.range_set_maximum(node, number),
            "step" => self.range_set_step(node, number),
            "page" => self.range_set_page(node, number),
            "value" => self.range_set_value(node, number),
            "ratio" => self.range_set_ratio(node, number),
            "fill_mode" => {
                if let Some(Kind::ProgressBar(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.fill = fill_mode_from(text);
                }
            }
            "show_percentage" => {
                if let Some(Kind::ProgressBar(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.show_percentage = number != 0.0;
                }
                self.update_minimum_size(node);
            }
            "vertical" => match self.control(node).map(|control| &control.kind) {
                Some(Kind::Slider(_) | Kind::Box(_)) => self.set_vertical(node, number != 0.0),
                Some(Kind::Scroll(_)) => {
                    if let Some(Kind::Scroll(data)) =
                        self.control_mut(node).map(|control| &mut control.kind)
                    {
                        data.vertical_enabled = number != 0.0;
                    }
                    self.queue_layout(node);
                }
                _ => return false,
            },
            "horizontal" => {
                if let Some(Kind::Scroll(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                {
                    data.horizontal_enabled = number != 0.0;
                }
                self.queue_layout(node);
            }
            "disabled" => self.button_set_disabled(node, number != 0.0),
            "toggle_mode" => self.button_set_toggle(node, number != 0.0),
            "pressed" => self.button_set_pressed(node, number != 0.0),
            "placeholder" | "editable" | "secret" | "max_length" => {
                let Some(Kind::LineEdit(data)) =
                    self.control_mut(node).map(|control| &mut control.kind)
                else {
                    return false;
                };
                match key {
                    "placeholder" => data.placeholder = text.to_vec(),
                    "editable" => data.editable = number != 0.0,
                    "secret" => data.secret = number != 0.0,
                    _ => data.max_length = number as usize,
                }
            }
            "separation" | "h_separation" | "v_separation" | "margin_left" | "margin_top"
            | "margin_right" | "margin_bottom" => self.override_constant(node, key, number as f32),
            "columns" => self.set_columns(node, number as u32),
            "current" => self.set_current_tab(node, number as usize),
            _ => return false,
        }
        true
    }

    /// One property of a control by its key, when it has it.
    pub fn get_property(&self, node: Handle, key: &str) -> Option<Value> {
        let control = self.control(node)?;
        let range = control.kind.range();
        let number = |value: f64| Some(Value::Number(value));
        match key {
            "text" => Some(Value::Text(match &control.kind {
                Kind::Label(data) => data.text.clone(),
                Kind::Button(data) => data.text.clone(),
                Kind::CheckBox(data) => data.text.clone(),
                Kind::LineEdit(data) => data.text.clone(),
                _ => return None,
            })),
            "placeholder" => match &control.kind {
                Kind::LineEdit(data) => Some(Value::Text(data.placeholder.clone())),
                _ => None,
            },
            "visible" => number(f64::from(u8::from(control.visible))),
            "value" => number(range?.value),
            "minimum" => number(range?.minimum),
            "maximum" => number(range?.maximum),
            "step" => number(range?.step),
            "page" => number(range?.page),
            "ratio" => number(crate::widgets::range_ratio(range?)),
            "disabled" => number(f64::from(u8::from(control.kind.button()?.disabled))),
            "toggle_mode" => number(f64::from(u8::from(control.kind.button()?.toggle))),
            "pressed" => number(f64::from(u8::from(control.kind.button()?.pressed))),
            "held" => number(f64::from(u8::from(control.kind.button()?.held))),
            "vertical" => match &control.kind {
                Kind::Slider(data) => number(f64::from(u8::from(data.vertical))),
                Kind::ScrollBar(data) => number(f64::from(u8::from(data.vertical))),
                Kind::Box(data) => number(f64::from(u8::from(data.vertical))),
                _ => None,
            },
            "columns" => match &control.kind {
                Kind::Grid(columns) => number(f64::from(*columns)),
                _ => None,
            },
            "current" => match &control.kind {
                Kind::Tabs(data) => number(data.current as f64),
                _ => None,
            },
            "editable" => match &control.kind {
                Kind::LineEdit(data) => number(f64::from(u8::from(data.editable))),
                _ => None,
            },
            "secret" => match &control.kind {
                Kind::LineEdit(data) => number(f64::from(u8::from(data.secret))),
                _ => None,
            },
            "caret" => match &control.kind {
                Kind::LineEdit(data) => number(data.caret as f64),
                _ => None,
            },
            "selecting" => match &control.kind {
                Kind::LineEdit(data) => number(f64::from(u8::from(data.has_selection()))),
                _ => None,
            },
            "open" => number(f64::from(u8::from(control.kind.popup()?.open))),
            "close_on_outside_click" => number(f64::from(u8::from(
                control.kind.popup()?.close_on_outside_click,
            ))),
            "item_count" => match &control.kind {
                Kind::PopupMenu(data) => number(data.items.len() as f64),
                _ => None,
            },
            "tab_count" => match &control.kind {
                Kind::Tabs(_) => number(self.tab_count(node) as f64),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether growth towards a side keeps the grow directions of the control.
    pub fn set_grow(
        &mut self,
        node: Handle,
        horizontal: Option<GrowDirection>,
        vertical: Option<GrowDirection>,
    ) {
        if let Some(control) = self.control_mut(node) {
            if let Some(horizontal) = horizontal {
                control.h_grow = horizontal;
            }
            if let Some(vertical) = vertical {
                control.v_grow = vertical;
            }
        }
        self.queue_layout(node);
    }
}
