//! A custom painter: an element whose painting is a closure.

use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Rect, Size};
use crate::style::{Length, Style, Styled};

/// What a canvas paints with.
type Painter<M> = Box<dyn FnMut(&mut PaintContext<'_, M>, Rect)>;

/// An element painted by a closure over the whole [`PaintContext`], for
/// lines, polylines, circles, triangles, rectangles, text and clips.
pub struct Canvas<M> {
    /// The painting.
    painter: Painter<M>,
    /// The size it asks for when its style gives none.
    size: Size,
    /// How the canvas is sized in its parent.
    style: Style,
}

/// A canvas of `size` painted by `painter` into the bounds it is given.
pub fn canvas<M>(
    size: Size,
    painter: impl FnMut(&mut PaintContext<'_, M>, Rect) + 'static,
) -> Canvas<M> {
    Canvas {
        painter: Box::new(painter),
        size,
        style: Style::default(),
    }
}

impl<M> Styled for Canvas<M> {
    /// How the canvas is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for Canvas<M> {
    /// The canvas's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The fixed lengths of the style, else the size given, else the room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        let pick = |length: Length, own: f32, room: f32| match length {
            Length::Px(pixels) => pixels,
            Length::Full if room.is_finite() => room,
            _ => own,
        };
        Size::new(
            pick(self.style.width, self.size.width, available.width),
            pick(self.style.height, self.size.height, available.height),
        )
    }

    /// Runs the painter with the bounds, clipped to them.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let painter = &mut self.painter;
        cx.with_clip(bounds, |cx| painter(cx, bounds));
    }
}
