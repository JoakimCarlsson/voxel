//! Painting helpers shared by the value, list and tree widgets.

use crate::color::Rgba;
use crate::draw::RectStyle;
use crate::element::{Interaction, PaintContext};
use crate::geometry::{Point, Rect};
use crate::text::FontStyle;

/// The fill of a framed control in a state of the input.
pub(crate) fn frame_fill<M>(cx: &PaintContext<'_, M>, interaction: Interaction) -> Rgba {
    let palette = cx.theme.palette;
    if interaction.pressed {
        palette.input_active
    } else if interaction.hovered {
        palette.input_hovered
    } else {
        palette.input_field
    }
}

/// Paints the frame of a control: the fill of its state, rounded corners and a
/// border that is the accent while the control is pressed or focused.
pub(crate) fn paint_frame<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    interaction: Interaction,
    border: Option<Rgba>,
) {
    let theme = cx.theme;
    let color = if interaction.pressed || interaction.focused {
        theme.accent
    } else {
        border.unwrap_or(theme.palette.border)
    };
    let fill = frame_fill(cx, interaction);
    cx.rect(
        bounds,
        &RectStyle::filled(fill)
            .rounded(theme.metrics.radius)
            .bordered(theme.metrics.border, color),
    );
}

/// The y that centres a line of `height` in `bounds`.
pub(crate) fn centered_y(bounds: Rect, height: f32) -> f32 {
    bounds.top() + ((bounds.height() - height) * 0.5).floor()
}

/// Draws a line of text with its left edge at `x`, centred vertically in
/// `bounds`; returns the width it took.
pub(crate) fn draw_text_at<M>(
    cx: &mut PaintContext<'_, M>,
    x: f32,
    bounds: Rect,
    content: &str,
    font: FontStyle,
    color: Rgba,
) -> f32 {
    let y = centered_y(bounds, font.line_height);
    cx.draw_text(Point::new(x, y), content, font, color)
}

/// Draws a line of text centred in `bounds`, cut short with an ellipsis when
/// it does not fit.
pub(crate) fn draw_text_centered<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    content: &str,
    font: FontStyle,
    color: Rgba,
) {
    let fitted = cx.text.truncate(content, font, bounds.width());
    let width = cx.measure_text(&fitted, font).width;
    let x = bounds.left() + ((bounds.width() - width) * 0.5).floor();
    cx.with_clip(bounds, |cx| {
        draw_text_at(cx, x, bounds, &fitted, font, color);
    });
}

/// Draws a glyph of the icon font centred in `bounds`.
pub(crate) fn draw_glyph<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    glyph: char,
    size: f32,
    color: Rgba,
) {
    let font = cx.theme.icon_font(size).with_line_height(size.round());
    let content = glyph.to_string();
    let run = cx.shape(&content, font);
    let origin = Point::new(
        bounds.left() + ((bounds.width() - run.width) * 0.5).floor(),
        bounds.top() + ((bounds.height() - run.height) * 0.5).floor(),
    );
    cx.draw_run(origin, &run, color);
}
