//! Style boxes, colours, constants and font sizes grouped by type with type
//! inheritance, and the built-in dark theme.

use std::collections::HashMap;

use crate::geometry::{Color, Margins, Rect, Vec2};
use crate::painter::Painter;

/// How a style box draws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StyleKind {
    /// Nothing.
    Empty,
    /// A rounded rectangle with an optional border.
    Flat,
    /// A nine-patch texture.
    Texture,
    /// A rule.
    Line,
}

impl StyleKind {
    /// The kind an integer names; empty for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Flat,
            2 => Self::Texture,
            3 => Self::Line,
            _ => Self::Empty,
        }
    }
}

/// A drawable background with content margins.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleBox {
    /// How the box draws.
    pub kind: StyleKind,
    /// The fill, or the tint of a texture or a rule.
    pub color: Color,
    /// The colour of the border.
    pub border_color: Color,
    /// The width of the border; none when zero.
    pub border_width: f32,
    /// How round the corners are.
    pub corner_radius: f32,
    /// The padding a widget lays out inside.
    pub content_margins: Margins,
    /// How far the box draws beyond the rectangle it is given.
    pub expand_margins: Margins,
    /// The texture of a texture box.
    pub texture: u64,
    /// The region of the texture in normalised coordinates; all of it when empty.
    pub texture_region: Rect,
    /// The nine-patch margins in pixels.
    pub texture_margins: Margins,
    /// Whether a rule runs down rather than across.
    pub vertical: bool,
    /// The thickness of a rule.
    pub thickness: f32,
    /// How far a rule extends before its beginning.
    pub grow_begin: f32,
    /// How far a rule extends past its end.
    pub grow_end: f32,
}

impl Default for StyleBox {
    /// An empty box with white colours and a thickness of one.
    fn default() -> Self {
        Self {
            kind: StyleKind::Empty,
            color: Color::default(),
            border_color: Color::default(),
            border_width: 0.0,
            corner_radius: 0.0,
            content_margins: Margins::default(),
            expand_margins: Margins::default(),
            texture: 0,
            texture_region: Rect::default(),
            texture_margins: Margins::default(),
            vertical: false,
            thickness: 1.0,
            grow_begin: 0.0,
            grow_end: 0.0,
        }
    }
}

impl StyleBox {
    /// The smallest size that fits the content margins and the style.
    pub fn minimum_size(&self) -> Vec2 {
        let mut result = self.content_margins.size();
        if self.kind == StyleKind::Texture {
            result = result.max(self.texture_margins.size());
        }
        if self.kind == StyleKind::Flat {
            result = result.max(Vec2::new(self.border_width * 2.0, self.border_width * 2.0));
        }
        result
    }

    /// The rectangle shrunk by the content margins.
    pub fn content_rect(&self, rect: Rect) -> Rect {
        Rect::new(
            rect.position + Vec2::new(self.content_margins.left, self.content_margins.top),
            (rect.size - self.content_margins.size()).max(Vec2::default()),
        )
    }

    /// Draws the box into a rectangle grown by the expand margins.
    pub fn draw(&self, painter: &dyn Painter, rect: Rect, modulate: Color) {
        if self.kind == StyleKind::Empty {
            return;
        }
        let target = Rect::new(
            rect.position - Vec2::new(self.expand_margins.left, self.expand_margins.top),
            rect.size + self.expand_margins.size(),
        );
        match self.kind {
            StyleKind::Flat => {
                if self.color.a > 0.0 {
                    painter.fill_rect(target, self.color.modulated(modulate), self.corner_radius);
                }
                if self.border_width > 0.0 && self.border_color.a > 0.0 {
                    painter.stroke_rect(
                        target,
                        self.border_color.modulated(modulate),
                        self.border_width,
                        self.corner_radius,
                    );
                }
            }
            StyleKind::Texture => {
                if self.texture != 0 {
                    self.draw_nine_patch(painter, target, modulate);
                }
            }
            StyleKind::Line => {
                let tint = self.color.modulated(modulate);
                if self.vertical {
                    let x = target.center().x;
                    painter.draw_line(
                        Vec2::new(x, target.top() - self.grow_begin),
                        Vec2::new(x, target.bottom() + self.grow_end),
                        tint,
                        self.thickness,
                    );
                } else {
                    let y = target.center().y;
                    painter.draw_line(
                        Vec2::new(target.left() - self.grow_begin, y),
                        Vec2::new(target.right() + self.grow_end, y),
                        tint,
                        self.thickness,
                    );
                }
            }
            StyleKind::Empty => {}
        }
    }

    /// Draws the texture as nine pieces, the corners unstretched.
    fn draw_nine_patch(&self, painter: &dyn Painter, rect: Rect, modulate: Color) {
        let region = if self.texture_region.size == Vec2::default() {
            Rect::new(Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0))
        } else {
            self.texture_region
        };
        let margin = self.texture_margins;
        let columns = [
            rect.left(),
            rect.left() + margin.left,
            rect.right() - margin.right,
            rect.right(),
        ];
        let rows = [
            rect.top(),
            rect.top() + margin.top,
            rect.bottom() - margin.bottom,
            rect.bottom(),
        ];
        let width = voxel_math::select_max(rect.size.x, 1.0);
        let height = voxel_math::select_max(rect.size.y, 1.0);
        let uv_columns = [
            region.left(),
            region.left() + region.size.x * margin.left / width,
            region.right() - region.size.x * margin.right / width,
            region.right(),
        ];
        let uv_rows = [
            region.top(),
            region.top() + region.size.y * margin.top / height,
            region.bottom() - region.size.y * margin.bottom / height,
            region.bottom(),
        ];
        let tint = self.color.modulated(modulate);
        for y in 0..3 {
            for x in 0..3 {
                let piece = Rect::new(
                    Vec2::new(columns[x], rows[y]),
                    Vec2::new(columns[x + 1] - columns[x], rows[y + 1] - rows[y]),
                );
                if piece.size.x <= 0.0 || piece.size.y <= 0.0 {
                    continue;
                }
                let uv = Rect::new(
                    Vec2::new(uv_columns[x], uv_rows[y]),
                    Vec2::new(
                        uv_columns[x + 1] - uv_columns[x],
                        uv_rows[y + 1] - uv_rows[y],
                    ),
                );
                painter.fill_texture_rect(piece, self.texture, uv, tint);
            }
        }
    }
}

/// A flat style box.
pub fn flat_style(color: Color, corner_radius: f32, content: Margins) -> StyleBox {
    StyleBox {
        kind: StyleKind::Flat,
        color,
        corner_radius,
        content_margins: content,
        ..StyleBox::default()
    }
}

/// A style box that draws nothing.
pub fn empty_style(content: Margins) -> StyleBox {
    StyleBox {
        kind: StyleKind::Empty,
        content_margins: content,
        ..StyleBox::default()
    }
}

/// The items one type of control has in a theme.
#[derive(Clone, Debug, Default)]
struct TypeEntry {
    /// The type this one inherits from; empty when it has none.
    base: String,
    /// The style boxes by name.
    styleboxes: HashMap<String, StyleBox>,
    /// The colours by name.
    colors: HashMap<String, Color>,
    /// The constants by name.
    constants: HashMap<String, f32>,
    /// The font sizes by name.
    font_sizes: HashMap<String, f32>,
}

/// Style boxes, colours, constants and font sizes grouped by type, with the
/// base type each type inherits from.
#[derive(Clone, Debug, Default)]
pub struct Theme {
    /// The items of each type.
    types: HashMap<String, TypeEntry>,
}

impl Theme {
    /// The entry of a type, made when it is absent.
    fn entry(&mut self, type_name: &str) -> &mut TypeEntry {
        self.types.entry(type_name.to_owned()).or_default()
    }

    /// Sets a style box.
    pub fn set_stylebox(&mut self, type_name: &str, name: &str, value: StyleBox) {
        self.entry(type_name)
            .styleboxes
            .insert(name.to_owned(), value);
    }

    /// Sets a colour.
    pub fn set_color(&mut self, type_name: &str, name: &str, value: Color) {
        self.entry(type_name).colors.insert(name.to_owned(), value);
    }

    /// Sets a constant.
    pub fn set_constant(&mut self, type_name: &str, name: &str, value: f32) {
        self.entry(type_name)
            .constants
            .insert(name.to_owned(), value);
    }

    /// Sets a font size.
    pub fn set_font_size(&mut self, type_name: &str, name: &str, value: f32) {
        self.entry(type_name)
            .font_sizes
            .insert(name.to_owned(), value);
    }

    /// Sets the type that `type_name` inherits from.
    pub fn set_type_base(&mut self, type_name: &str, base: &str) {
        self.entry(type_name).base = base.to_owned();
    }

    /// A style box, when the theme has it.
    pub fn stylebox(&self, type_name: &str, name: &str) -> Option<&StyleBox> {
        self.types.get(type_name)?.styleboxes.get(name)
    }

    /// A colour, when the theme has it.
    pub fn color(&self, type_name: &str, name: &str) -> Option<Color> {
        self.types.get(type_name)?.colors.get(name).copied()
    }

    /// A constant, when the theme has it.
    pub fn constant(&self, type_name: &str, name: &str) -> Option<f32> {
        self.types.get(type_name)?.constants.get(name).copied()
    }

    /// A font size, when the theme has it.
    pub fn font_size(&self, type_name: &str, name: &str) -> Option<f32> {
        self.types.get(type_name)?.font_sizes.get(name).copied()
    }

    /// The base of a type; empty when it has none.
    pub fn type_base(&self, type_name: &str) -> &str {
        self.types
            .get(type_name)
            .map_or("", |entry| entry.base.as_str())
    }

    /// Whether the theme has entries for a type.
    pub fn has_type(&self, type_name: &str) -> bool {
        self.types.contains_key(type_name)
    }

    /// Removes every type.
    pub fn clear(&mut self) {
        self.types.clear();
    }
}

/// The surface colour.
const SURFACE: Color = Color::new(0.12, 0.13, 0.15, 0.94);
/// A raised surface.
const SURFACE_RAISED: Color = Color::new(0.17, 0.19, 0.22, 1.0);
/// A hovered surface.
const SURFACE_HOVER: Color = Color::new(0.22, 0.25, 0.29, 1.0);
/// A pressed surface.
const SURFACE_PRESSED: Color = Color::new(0.10, 0.11, 0.13, 1.0);
/// A sunken surface.
const SURFACE_SUNKEN: Color = Color::new(0.07, 0.08, 0.09, 1.0);
/// Outlines.
const OUTLINE: Color = Color::new(0.30, 0.33, 0.38, 1.0);
/// The accent.
const ACCENT: Color = Color::new(0.29, 0.56, 0.89, 1.0);
/// The accent, faded for selections.
const ACCENT_DIM: Color = Color::new(0.29, 0.56, 0.89, 0.35);
/// Text.
const TEXT: Color = Color::new(0.88, 0.90, 0.93, 1.0);
/// Quiet text.
const TEXT_DIM: Color = Color::new(0.58, 0.61, 0.66, 1.0);
/// Disabled text.
const TEXT_DISABLED: Color = Color::new(0.40, 0.42, 0.45, 1.0);

/// The font size.
const BASE_FONT_SIZE: f32 = 16.0;
/// The corner radius.
const BASE_RADIUS: f32 = 4.0;

/// Margins with the same amount on every side.
const fn uniform(amount: f32) -> Margins {
    Margins::new(amount, amount, amount, amount)
}

/// Margins with `horizontal` on the left and right and `vertical` on the top
/// and bottom.
const fn padded(horizontal: f32, vertical: f32) -> Margins {
    Margins::new(horizontal, vertical, horizontal, vertical)
}

/// The built-in dark theme.
pub fn default_theme() -> Theme {
    let mut theme = Theme::default();
    let clear = Color::new(0.0, 0.0, 0.0, 0.0);
    let none = Margins::default();

    theme.set_font_size("Control", "font_size", BASE_FONT_SIZE);
    theme.set_color("Control", "font_color", TEXT);

    theme.set_stylebox(
        "Panel",
        "panel",
        flat_style(SURFACE, BASE_RADIUS, uniform(8.0)),
    );
    theme.set_stylebox(
        "PanelContainer",
        "panel",
        flat_style(SURFACE, BASE_RADIUS, uniform(8.0)),
    );

    theme.set_color("Label", "font_color", TEXT);
    theme.set_color("Label", "font_shadow_color", clear);
    theme.set_font_size("Label", "font_size", BASE_FONT_SIZE);
    theme.set_constant("Label", "line_spacing", 2.0);

    theme.set_constant("BoxContainer", "separation", 6.0);
    theme.set_constant("GridContainer", "h_separation", 6.0);
    theme.set_constant("GridContainer", "v_separation", 6.0);
    theme.set_constant("MarginContainer", "margin_left", 0.0);
    theme.set_constant("MarginContainer", "margin_top", 0.0);
    theme.set_constant("MarginContainer", "margin_right", 0.0);
    theme.set_constant("MarginContainer", "margin_bottom", 0.0);

    let mut button_normal = flat_style(SURFACE_RAISED, BASE_RADIUS, padded(12.0, 6.0));
    button_normal.border_width = 1.0;
    button_normal.border_color = OUTLINE;
    let mut button_hover = button_normal.clone();
    button_hover.color = SURFACE_HOVER;
    let mut button_pressed = button_normal.clone();
    button_pressed.color = SURFACE_PRESSED;
    let mut button_disabled = button_normal.clone();
    button_disabled.color = SURFACE_SUNKEN;
    button_disabled.border_color = OUTLINE.with_alpha(0.4);
    let mut button_focus = empty_style(padded(12.0, 6.0));
    button_focus.kind = StyleKind::Flat;
    button_focus.color = clear;
    button_focus.border_width = 1.0;
    button_focus.border_color = ACCENT;
    button_focus.corner_radius = BASE_RADIUS;

    theme.set_stylebox("Button", "normal", button_normal);
    theme.set_stylebox("Button", "hover", button_hover);
    theme.set_stylebox("Button", "pressed", button_pressed);
    theme.set_stylebox("Button", "disabled", button_disabled);
    theme.set_stylebox("Button", "focus", button_focus.clone());
    theme.set_color("Button", "font_color", TEXT);
    theme.set_color("Button", "font_hover_color", TEXT);
    theme.set_color("Button", "font_pressed_color", TEXT);
    theme.set_color("Button", "font_disabled_color", TEXT_DISABLED);
    theme.set_font_size("Button", "font_size", BASE_FONT_SIZE);
    theme.set_constant("Button", "h_separation", 6.0);

    theme.set_stylebox("CheckBox", "normal", empty_style(padded(4.0, 4.0)));
    theme.set_stylebox("CheckBox", "focus", button_focus);
    theme.set_color("CheckBox", "font_color", TEXT);
    theme.set_color("CheckBox", "font_disabled_color", TEXT_DISABLED);
    theme.set_color("CheckBox", "box_color", SURFACE_SUNKEN);
    theme.set_color("CheckBox", "box_border_color", OUTLINE);
    theme.set_color("CheckBox", "check_color", ACCENT);
    theme.set_font_size("CheckBox", "font_size", BASE_FONT_SIZE);
    theme.set_constant("CheckBox", "h_separation", 8.0);
    theme.set_constant("CheckBox", "box_size", 16.0);

    theme.set_stylebox(
        "ProgressBar",
        "background",
        flat_style(SURFACE_SUNKEN, BASE_RADIUS, none),
    );
    theme.set_stylebox("ProgressBar", "fill", flat_style(ACCENT, BASE_RADIUS, none));
    theme.set_color("ProgressBar", "font_color", TEXT);
    theme.set_font_size("ProgressBar", "font_size", 13.0);
    theme.set_constant("ProgressBar", "minimum_height", 18.0);

    theme.set_stylebox("Slider", "slider", flat_style(SURFACE_SUNKEN, 3.0, none));
    theme.set_stylebox("Slider", "grabber_area", flat_style(ACCENT, 3.0, none));
    theme.set_color("Slider", "grabber_color", TEXT);
    theme.set_color("Slider", "grabber_hover_color", ACCENT);
    theme.set_constant("Slider", "grabber_size", 14.0);
    theme.set_constant("Slider", "thickness", 6.0);

    theme.set_stylebox("ScrollBar", "scroll", flat_style(SURFACE_SUNKEN, 3.0, none));
    theme.set_stylebox(
        "ScrollBar",
        "grabber",
        flat_style(TEXT_DIM.with_alpha(0.5), 3.0, none),
    );
    theme.set_stylebox(
        "ScrollBar",
        "grabber_hover",
        flat_style(TEXT_DIM.with_alpha(0.8), 3.0, none),
    );
    theme.set_constant("ScrollBar", "thickness", 10.0);
    theme.set_constant("ScrollBar", "minimum_grabber", 24.0);

    theme.set_constant("ScrollContainer", "wheel_step", 48.0);

    let mut edit_normal = flat_style(SURFACE_SUNKEN, BASE_RADIUS, padded(8.0, 5.0));
    edit_normal.border_width = 1.0;
    edit_normal.border_color = OUTLINE;
    let mut edit_focus = edit_normal.clone();
    edit_focus.border_color = ACCENT;
    let mut edit_read_only = edit_normal.clone();
    edit_read_only.color = SURFACE;
    theme.set_stylebox("LineEdit", "normal", edit_normal);
    theme.set_stylebox("LineEdit", "focus", edit_focus);
    theme.set_stylebox("LineEdit", "read_only", edit_read_only);
    theme.set_color("LineEdit", "font_color", TEXT);
    theme.set_color("LineEdit", "placeholder_color", TEXT_DISABLED);
    theme.set_color("LineEdit", "selection_color", ACCENT_DIM);
    theme.set_color("LineEdit", "caret_color", TEXT);
    theme.set_font_size("LineEdit", "font_size", BASE_FONT_SIZE);
    theme.set_constant("LineEdit", "minimum_width", 80.0);
    theme.set_constant("LineEdit", "caret_width", 1.0);

    theme.set_stylebox(
        "TabContainer",
        "panel",
        flat_style(SURFACE, BASE_RADIUS, uniform(8.0)),
    );
    theme.set_stylebox(
        "TabContainer",
        "tab_selected",
        flat_style(SURFACE, BASE_RADIUS, padded(12.0, 6.0)),
    );
    theme.set_stylebox(
        "TabContainer",
        "tab_unselected",
        flat_style(SURFACE_SUNKEN, BASE_RADIUS, padded(12.0, 6.0)),
    );
    theme.set_stylebox(
        "TabContainer",
        "tab_hovered",
        flat_style(SURFACE_HOVER, BASE_RADIUS, padded(12.0, 6.0)),
    );
    theme.set_color("TabContainer", "font_selected_color", TEXT);
    theme.set_color("TabContainer", "font_unselected_color", TEXT_DIM);
    theme.set_font_size("TabContainer", "font_size", BASE_FONT_SIZE);
    theme.set_constant("TabContainer", "h_separation", 2.0);

    theme.set_stylebox(
        "PopupMenu",
        "panel",
        flat_style(SURFACE_RAISED, BASE_RADIUS, uniform(4.0)),
    );
    theme.set_stylebox("PopupMenu", "hover", flat_style(ACCENT, 3.0, none));
    theme.set_color("PopupMenu", "font_color", TEXT);
    theme.set_color("PopupMenu", "font_disabled_color", TEXT_DISABLED);
    theme.set_color("PopupMenu", "font_shortcut_color", TEXT_DIM);
    theme.set_color("PopupMenu", "separator_color", OUTLINE);
    theme.set_color("PopupMenu", "check_color", ACCENT);
    theme.set_font_size("PopupMenu", "font_size", BASE_FONT_SIZE);
    theme.set_constant("PopupMenu", "h_separation", 24.0);
    theme.set_constant("PopupMenu", "v_separation", 4.0);
    theme.set_constant("PopupMenu", "item_padding", 8.0);

    theme.set_stylebox(
        "Popup",
        "panel",
        flat_style(SURFACE_RAISED, BASE_RADIUS, uniform(4.0)),
    );

    theme
}
