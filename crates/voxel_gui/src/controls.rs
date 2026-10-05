//! Small controls: selectable rows, checkbox rows, tool buttons, separators,
//! progress bars, spinners and the tooltip wrapper.

use std::rc::Rc;
use std::time::Duration;

use crate::behavior::{Behavior, Interactive};
use crate::color::Rgba;
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::icons;
use crate::input::CursorShape;
use crate::label::Tone;
use crate::paint_kit::{centered_y, draw_glyph, draw_text_at, draw_text_centered};
use crate::style::{Length, Style, Styled};

/// How often animated controls ask for a frame.
const FRAME: Duration = Duration::from_millis(16);

/// A row of a list that is chosen by clicking it.
///
/// It takes every handler of [`Interactive`]: a click reports the modifiers
/// held, so a list can extend its selection, and the row can be a drag source
/// or a drop target.
pub struct Selectable<M> {
    /// The words.
    label: String,
    /// An icon before the words.
    icon: Option<char>,
    /// Text against the right edge.
    trailing: Option<String>,
    /// Whether the row is chosen.
    selected: bool,
    /// Whether the row refuses input and is dim.
    disabled: bool,
    /// The colour tone of the words.
    tone: Tone,
    /// The tallest the row is, if not the theme's row height.
    height: Option<f32>,
    /// How the row is sized in its parent.
    style: Style,
    /// What the row does with input.
    behavior: Behavior<M>,
}

/// A row labelled `label`, chosen or not.
pub fn selectable<M>(label: impl Into<String>, selected: bool) -> Selectable<M> {
    Selectable {
        label: label.into(),
        icon: None,
        trailing: None,
        selected,
        disabled: false,
        tone: Tone::Primary,
        height: None,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> Selectable<M> {
    /// Puts an icon before the label.
    pub fn icon(mut self, glyph: char) -> Self {
        self.icon = Some(glyph);
        self
    }

    /// Puts secondary text against the right edge.
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// Refuses input and draws the row dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Takes the colour of a tone for the label.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Makes the row `height` tall instead of one line.
    pub fn row_height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
}

impl<M> Styled for Selectable<M> {
    /// How the row is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for Selectable<M> {
    /// What the row does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// The height of a list row in a theme.
pub fn row_height(theme: &crate::theme::Theme) -> f32 {
    theme.line_height(theme.type_scale.body) + 4.0
}

impl<M> Element<M> for Selectable<M> {
    /// The row's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// One line tall, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let font = cx.theme.body();
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => cx.measure_text(&self.label, font).width + 12.0,
        };
        Size::new(width, self.height.unwrap_or_else(|| row_height(cx.theme)))
    }

    /// Paints the fill of the row's state, the icon, the label and the
    /// trailing text.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let mut behavior = std::mem::take(&mut self.behavior);
        if self.disabled {
            behavior.click = None;
            behavior.double_click = None;
            behavior.secondary_click = None;
            behavior.drag_source = None;
        }
        behavior.cursor.get_or_insert(CursorShape::Arrow);
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let radius = theme.metrics.radius;
        if self.selected {
            cx.rect(bounds, &RectStyle::filled(theme.selection).rounded(radius));
        }
        if (interaction.hovered || interaction.pressed) && !self.disabled {
            let alpha = if self.selected { 0.5 } else { 1.0 };
            let fill = if interaction.pressed {
                palette.input_active
            } else {
                palette.input_hovered
            };
            cx.rect(
                bounds,
                &RectStyle::filled(fill.alpha(alpha)).rounded(radius),
            );
        }
        if interaction.drop_hovered {
            cx.rect(
                bounds,
                &RectStyle::filled(theme.accent.alpha(0.2))
                    .rounded(radius)
                    .bordered(1.0, theme.accent),
            );
        } else if interaction.focused {
            cx.rect(
                bounds,
                &RectStyle::filled(Rgba::TRANSPARENT)
                    .rounded(radius)
                    .bordered(1.0, theme.accent),
            );
        }
        let color = if self.disabled {
            palette.text_disabled
        } else {
            self.tone.color(theme)
        };
        let mut x = bounds.left() + 6.0;
        if let Some(glyph) = self.icon {
            let slot = Rect::from_xywh(x, bounds.top(), font.line_height, bounds.height());
            draw_glyph(cx, slot, glyph, font.size + 1.0, palette.text_secondary);
            x += font.line_height + 4.0;
        }
        let mut right = bounds.right() - 6.0;
        if let Some(trailing) = &self.trailing {
            let width = cx.measure_text(trailing, font).width;
            draw_text_at(
                cx,
                right - width,
                bounds,
                trailing,
                font,
                palette.text_secondary,
            );
            right -= width + 8.0;
        }
        let label = cx.text.truncate(&self.label, font, (right - x).max(0.0));
        draw_text_at(cx, x, bounds, &label, font, color);
    }
}

/// A checkbox that is a whole row, with the label beside the box.
pub struct CheckRow<M> {
    /// The words.
    label: String,
    /// Whether the box is checked.
    checked: bool,
    /// Whether the box is at the right edge instead of the left.
    box_trailing: bool,
    /// Whether the row refuses input and is dim.
    disabled: bool,
    /// What a click sends, given the new value.
    on_toggle: Option<Rc<dyn Fn(bool) -> M>>,
    /// How the row is sized in its parent.
    style: Style,
    /// What the row does besides toggling.
    behavior: Behavior<M>,
}

/// A checkbox row labelled `label`.
pub fn check_row<M>(label: impl Into<String>, checked: bool) -> CheckRow<M> {
    CheckRow {
        label: label.into(),
        checked,
        box_trailing: false,
        disabled: false,
        on_toggle: None,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> CheckRow<M> {
    /// Puts the box against the right edge, after the label.
    pub fn box_trailing(mut self) -> Self {
        self.box_trailing = true;
        self
    }

    /// Refuses input and draws the row dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sends what `build` makes of the new value when the row is clicked.
    pub fn on_toggle(mut self, build: impl Fn(bool) -> M + 'static) -> Self {
        self.on_toggle = Some(Rc::new(build));
        self
    }
}

impl<M> Styled for CheckRow<M> {
    /// How the row is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for CheckRow<M> {
    /// What the row does with input besides toggling.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M: 'static> Element<M> for CheckRow<M> {
    /// The row's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// One control tall, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => {
                cx.measure_text(&self.label, cx.theme.body()).width
                    + cx.theme.metrics.checkbox
                    + 12.0
            }
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the box and the label.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor.get_or_insert(CursorShape::Arrow);
        if let (Some(build), false) = (self.on_toggle.clone(), self.disabled) {
            let next = !self.checked;
            behavior.click = Some(Rc::new(move |_| Some(build(next))));
        }
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let dim = if self.disabled { 0.5 } else { 1.0 };
        if interaction.hovered && !self.disabled {
            cx.rect(
                bounds,
                &RectStyle::filled(palette.input_hovered.alpha(0.5)).rounded(theme.metrics.radius),
            );
        }
        let side = theme.metrics.checkbox;
        let box_x = if self.box_trailing {
            bounds.right() - side - 4.0
        } else {
            bounds.left() + 4.0
        };
        let box_rect = Rect::from_xywh(box_x, centered_y(bounds, side), side, side);
        if self.checked {
            cx.rect(
                box_rect,
                &RectStyle::filled(theme.accent.alpha(dim)).rounded(theme.metrics.radius),
            );
            let inset = side * 0.22;
            let tick = [
                Point::new(box_rect.left() + inset, box_rect.top() + side * 0.52),
                Point::new(
                    box_rect.left() + side * 0.43,
                    box_rect.bottom() - inset * 1.25,
                ),
                Point::new(box_rect.right() - inset, box_rect.top() + inset * 1.2),
            ];
            cx.polyline(&tick, palette.window_background, 1.6, false);
        } else {
            cx.rect(
                box_rect,
                &RectStyle::filled(palette.input_field.alpha(dim))
                    .rounded(theme.metrics.radius)
                    .bordered(theme.metrics.border, palette.border),
            );
        }
        let (x, right) = if self.box_trailing {
            (bounds.left() + 6.0, box_rect.left() - 6.0)
        } else {
            (box_rect.right() + 6.0, bounds.right() - 6.0)
        };
        let label = cx.text.truncate(&self.label, font, (right - x).max(0.0));
        draw_text_at(cx, x, bounds, &label, font, palette.text.alpha(dim));
    }
}

/// A button for a tool or a mode that stays pressed while it is selected.
pub struct ToggleButton<M> {
    /// The words, if any.
    label: Option<String>,
    /// The icon, if any.
    glyph: Option<char>,
    /// Whether the tool is selected.
    selected: bool,
    /// Whether the button refuses input and is dim.
    disabled: bool,
    /// How the button is sized in its parent.
    style: Style,
    /// What the button does with input.
    behavior: Behavior<M>,
}

/// A tool button with an icon.
pub fn toggle_button<M>(glyph: char, selected: bool) -> ToggleButton<M> {
    ToggleButton {
        label: None,
        glyph: Some(glyph),
        selected,
        disabled: false,
        style: Style::default(),
        behavior: Behavior::default(),
    }
}

/// A tool button with a label.
pub fn toggle_label<M>(label: impl Into<String>, selected: bool) -> ToggleButton<M> {
    ToggleButton {
        label: Some(label.into()),
        glyph: None,
        selected,
        disabled: false,
        style: Style::default(),
        behavior: Behavior::default(),
    }
}

impl<M> ToggleButton<M> {
    /// Puts a label beside the icon.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Refuses input and draws the button dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<M> Styled for ToggleButton<M> {
    /// How the button is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for ToggleButton<M> {
    /// What the button does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M> Element<M> for ToggleButton<M> {
    /// The button's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A square for an icon alone, else icon and label in a frame.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let height = cx.theme.control_height();
        let font = cx.theme.body();
        let mut width = 0.0;
        if self.glyph.is_some() {
            width += font.line_height;
        }
        if let Some(label) = &self.label {
            if self.glyph.is_some() {
                width += 4.0;
            }
            width += cx.measure_text(label, font).width;
        }
        let width = if self.label.is_none() {
            height
        } else {
            width + cx.theme.metrics.frame_padding.horizontal()
        };
        Size::new(width, height)
    }

    /// Paints the frame of the button's state, the icon and the label.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let mut behavior = std::mem::take(&mut self.behavior);
        if self.disabled {
            behavior.click = None;
        }
        behavior.cursor.get_or_insert(CursorShape::Arrow);
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let live = !self.disabled;
        let (fill, border) = if self.selected {
            (
                theme
                    .accent
                    .alpha(if interaction.pressed { 0.5 } else { 0.32 }),
                theme.accent,
            )
        } else if interaction.pressed && live {
            (palette.input_active, palette.border)
        } else if interaction.hovered && live {
            (palette.input_hovered, palette.border)
        } else {
            (Rgba::TRANSPARENT, Rgba::TRANSPARENT)
        };
        cx.rect(
            bounds,
            &RectStyle::filled(fill)
                .rounded(theme.metrics.radius)
                .bordered(theme.metrics.border, border),
        );
        let color = if self.disabled {
            palette.text_disabled
        } else if self.selected {
            theme.accent
        } else {
            palette.text
        };
        let mut content = 0.0;
        let label_width = self
            .label
            .as_ref()
            .map_or(0.0, |label| cx.measure_text(label, font).width);
        if self.glyph.is_some() {
            content += font.line_height;
        }
        if self.label.is_some() {
            content += label_width;
            if self.glyph.is_some() {
                content += 4.0;
            }
        }
        let mut x = bounds.left() + ((bounds.width() - content) * 0.5).floor();
        if let Some(glyph) = self.glyph {
            let slot = Rect::from_xywh(x, bounds.top(), font.line_height, bounds.height());
            draw_glyph(cx, slot, glyph, font.size + 1.0, color);
            x += font.line_height + 4.0;
        }
        if let Some(label) = &self.label {
            draw_text_at(cx, x, bounds, label, font, color);
        }
    }
}

/// A line across the room offered.
pub struct Separator {
    /// Whether the line is vertical.
    vertical: bool,
    /// The space left on each side of the line.
    margin: f32,
    /// How the line is sized in its parent.
    style: Style,
}

/// A horizontal line with a little space around it.
pub fn separator() -> Separator {
    Separator {
        vertical: false,
        margin: 3.0,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

/// A vertical line with a little space around it.
pub fn separator_vertical() -> Separator {
    Separator {
        vertical: true,
        margin: 3.0,
        style: Style {
            height: Length::Full,
            ..Style::default()
        },
    }
}

impl Separator {
    /// Changes the space on each side of the line.
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }
}

impl Styled for Separator {
    /// How the line is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for Separator {
    /// The separator's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A pixel wide, with the margin around it.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let thickness = cx.theme.metrics.border + self.margin * 2.0;
        if self.vertical {
            let height = if available.height.is_finite() {
                available.height
            } else {
                0.0
            };
            Size::new(thickness, height)
        } else {
            let width = if available.width.is_finite() {
                available.width
            } else {
                0.0
            };
            Size::new(width, thickness)
        }
    }

    /// Draws the line in the middle of the bounds.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let color = cx.theme.palette.border;
        let thickness = cx.theme.metrics.border;
        let line = if self.vertical {
            Rect::from_xywh(
                bounds.left() + self.margin,
                bounds.top(),
                thickness,
                bounds.height(),
            )
        } else {
            Rect::from_xywh(
                bounds.left(),
                bounds.top() + self.margin,
                bounds.width(),
                thickness,
            )
        };
        cx.fill_rect(line, color);
    }
}

/// A line with a caption in it.
pub struct SeparatorText {
    /// The words.
    label: String,
    /// How the line is sized in its parent.
    style: Style,
}

/// A separator carrying `label`.
pub fn separator_text(label: impl Into<String>) -> SeparatorText {
    SeparatorText {
        label: label.into(),
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

impl Styled for SeparatorText {
    /// How the separator is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for SeparatorText {
    /// The separator's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A line of text with a little space above and below.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let font = cx.theme.body();
        let width = if available.width.is_finite() {
            available.width
        } else {
            cx.measure_text(&self.label, font).width + 24.0
        };
        Size::new(width, font.line_height + 8.0)
    }

    /// Draws a short line, the label and a line to the edge.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let thickness = theme.metrics.border;
        let y = bounds.top() + (bounds.height() * 0.5).floor();
        let lead = 10.0;
        cx.fill_rect(
            Rect::from_xywh(bounds.left(), y, lead, thickness),
            palette.border,
        );
        let x = bounds.left() + lead + 6.0;
        let width = draw_text_at(cx, x, bounds, &self.label, font, palette.text_secondary);
        let rest = x + width + 6.0;
        if rest < bounds.right() {
            cx.fill_rect(
                Rect::from_xywh(rest, y, bounds.right() - rest, thickness),
                palette.border,
            );
        }
    }
}

/// A bar filled to a fraction, or sweeping while the fraction is unknown.
pub struct ProgressBar {
    /// How far along, from zero to one; none while unknown.
    fraction: Option<f32>,
    /// Text over the bar.
    overlay: Option<String>,
    /// The colour of the filled part; the accent when unset.
    color: Option<Rgba>,
    /// How the bar is sized in its parent.
    style: Style,
}

/// A progress bar at `fraction`, or an indeterminate one for none.
pub fn progress_bar(fraction: Option<f32>) -> ProgressBar {
    ProgressBar {
        fraction,
        overlay: None,
        color: None,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

impl ProgressBar {
    /// Puts text over the bar.
    pub fn overlay(mut self, text: impl Into<String>) -> Self {
        self.overlay = Some(text.into());
        self
    }

    /// Fills the bar with a colour instead of the accent.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

impl Styled for ProgressBar {
    /// How the bar is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for ProgressBar {
    /// The bar's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// One line tall, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 120.0,
        };
        let height = match self.style.height {
            Length::Px(pixels) => pixels,
            _ => cx.theme.line_height(cx.theme.type_scale.body),
        };
        Size::new(width, height)
    }

    /// Paints the track, the filled part and the overlay.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let radius = theme.metrics.radius;
        cx.rect(
            bounds,
            &RectStyle::filled(palette.input_field)
                .rounded(radius)
                .bordered(theme.metrics.border, palette.border),
        );
        let inner = bounds.inset(theme.metrics.border);
        let color = self.color.unwrap_or(theme.accent);
        let filled = match self.fraction {
            Some(fraction) => Rect::from_xywh(
                inner.left(),
                inner.top(),
                inner.width() * fraction.clamp(0.0, 1.0),
                inner.height(),
            ),
            None => {
                let phase = (cx.now().as_secs_f32() * 0.8).fract();
                let length = inner.width() * 0.3;
                let start = inner.left() + (inner.width() + length) * phase - length;
                let left = start.max(inner.left());
                let right = (start + length).min(inner.right());
                cx.request_wake(cx.now() + FRAME * 2);
                Rect::from_xywh(left, inner.top(), (right - left).max(0.0), inner.height())
            }
        };
        if !filled.is_empty() {
            cx.rect(
                filled,
                &RectStyle::filled(color.alpha(0.85)).rounded(radius),
            );
        }
        if let Some(text) = &self.overlay {
            draw_text_centered(cx, bounds, text, theme.small(), palette.text);
        }
    }
}

/// A rotating arc that shows something is busy.
pub struct Spinner {
    /// The radius of the arc.
    radius: f32,
    /// The colour; the accent when unset.
    color: Option<Rgba>,
    /// How the spinner is sized in its parent.
    style: Style,
}

/// A spinner with an arc of `radius` pixels.
pub fn spinner(radius: f32) -> Spinner {
    Spinner {
        radius,
        color: None,
        style: Style::default(),
    }
}

impl Spinner {
    /// Draws the arc in a colour instead of the accent.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

impl Styled for Spinner {
    /// How the spinner is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for Spinner {
    /// The spinner's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A square holding the arc.
    fn measure(&mut self, _available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        Size::new(self.radius * 2.0, self.radius * 2.0)
    }

    /// Draws the arc at the angle of the time and asks for the next frame.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let color = self.color.unwrap_or(cx.theme.accent);
        let center = bounds.center();
        let turn = cx.now().as_secs_f32() * 3.0 * std::f32::consts::TAU / 2.0;
        let radius = (bounds.width().min(bounds.height()) * 0.5 - 1.0).max(1.0);
        let points: Vec<Point> = (0..=24)
            .map(|step| {
                let angle = turn + 4.2 * step as f32 / 24.0;
                Point::new(
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                )
            })
            .collect();
        cx.polyline(&points, color, 2.0, false);
        cx.request_wake(cx.now() + FRAME);
    }
}

/// An element that shows a tooltip while the pointer rests on it.
pub struct TooltipWrap<M> {
    /// The words.
    text: Rc<str>,
    /// What the tooltip is for.
    child: Box<dyn Element<M>>,
}

/// `child`, with `text` shown after the pointer rests on it.
pub fn tooltip<M>(child: impl IntoElement<M>, text: impl AsRef<str>) -> TooltipWrap<M> {
    TooltipWrap {
        text: Rc::from(text.as_ref()),
        child: child.into_element(),
    }
}

impl<M> Element<M> for TooltipWrap<M> {
    /// The child's own style.
    fn layout_style(&self) -> Style {
        self.child.layout_style()
    }

    /// Whatever the child measures to.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.child.measure(available, cx)
    }

    /// Paints the child inside a region that carries the tooltip.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        cx.begin_region(
            bounds,
            Behavior {
                tooltip: Some(self.text.clone()),
                ..Behavior::default()
            },
        );
        self.child.paint(bounds, cx);
        cx.end_region();
    }
}

/// The glyph that stands for an open or closed disclosure.
pub(crate) fn disclosure_glyph(open: bool) -> char {
    if open {
        icons::DOWN
    } else {
        icons::CHEVRON_RIGHT
    }
}
