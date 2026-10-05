//! What a tree draws and measures with: a [`Painter`], which the caller backs
//! with its own canvas, and the [`NullPainter`] that draws nothing and
//! measures text with fixed ratios.

use crate::geometry::{Color, Rect, Vec2};

/// The vertical measurements of a font at one size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FontMetrics {
    /// The distance from the top of a line to its baseline.
    pub ascent: f32,
    /// The distance from the baseline to the bottom of a line.
    pub descent: f32,
    /// The distance between two lines.
    pub line_height: f32,
}

/// A two-dimensional drawing target that can also measure text. The offset
/// stack belongs to the target: everything drawn lands translated by the
/// accumulated offset.
pub trait Painter: Send + Sync {
    /// Translates what follows by `delta` until the matching pop.
    fn push_offset(&self, delta: Vec2);
    /// Restores the offset before the last push.
    fn pop_offset(&self);
    /// The accumulated offset.
    fn offset(&self) -> Vec2;
    /// Intersects drawing with `rect` until the matching pop.
    fn push_clip(&self, rect: Rect);
    /// Removes the most recent clip.
    fn pop_clip(&self);
    /// Fills a rectangle with rounded corners.
    fn fill_rect(&self, rect: Rect, color: Color, corner_radius: f32);
    /// Outlines a rectangle.
    fn stroke_rect(&self, rect: Rect, color: Color, width: f32, corner_radius: f32);
    /// Draws a region of a texture into a rectangle.
    fn fill_texture_rect(&self, rect: Rect, texture: u64, uv: Rect, modulate: Color);
    /// Draws a line segment.
    fn draw_line(&self, from: Vec2, to: Vec2, color: Color, width: f32);
    /// Draws a line of UTF-8 text with its top left at `position`.
    fn draw_text(&self, position: Vec2, text: &[u8], font_size: f32, color: Color);
    /// The width and height of a line of text.
    fn measure_text(&self, text: &[u8], font_size: f32) -> Vec2;
    /// The font measurements at a size.
    fn metrics(&self, font_size: f32) -> FontMetrics;
}

/// Half the font size per byte of text.
const NULL_ADVANCE_RATIO: f32 = 0.5;
/// A line is this many font sizes tall.
const NULL_LINE_RATIO: f32 = 1.25;
/// The descent is this many font sizes.
const NULL_DESCENT_RATIO: f32 = 0.25;

/// A painter that draws nothing and estimates text from the font size alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullPainter;

impl Painter for NullPainter {
    /// Ignores the offset.
    fn push_offset(&self, _delta: Vec2) {}

    /// Ignores the pop.
    fn pop_offset(&self) {}

    /// Always zero.
    fn offset(&self) -> Vec2 {
        Vec2::default()
    }

    /// Ignores the clip.
    fn push_clip(&self, _rect: Rect) {}

    /// Ignores the pop.
    fn pop_clip(&self) {}

    /// Draws nothing.
    fn fill_rect(&self, _rect: Rect, _color: Color, _corner_radius: f32) {}

    /// Draws nothing.
    fn stroke_rect(&self, _rect: Rect, _color: Color, _width: f32, _corner_radius: f32) {}

    /// Draws nothing.
    fn fill_texture_rect(&self, _rect: Rect, _texture: u64, _uv: Rect, _modulate: Color) {}

    /// Draws nothing.
    fn draw_line(&self, _from: Vec2, _to: Vec2, _color: Color, _width: f32) {}

    /// Draws nothing.
    fn draw_text(&self, _position: Vec2, _text: &[u8], _font_size: f32, _color: Color) {}

    /// Half the font size per byte wide and 1.25 font sizes tall.
    fn measure_text(&self, text: &[u8], font_size: f32) -> Vec2 {
        Vec2::new(
            text.len() as f32 * font_size * NULL_ADVANCE_RATIO,
            font_size * NULL_LINE_RATIO,
        )
    }

    /// An ascent of one font size, a quarter descent and a 1.25 line height.
    fn metrics(&self, font_size: f32) -> FontMetrics {
        FontMetrics {
            ascent: font_size,
            descent: font_size * NULL_DESCENT_RATIO,
            line_height: font_size * NULL_LINE_RATIO,
        }
    }
}
