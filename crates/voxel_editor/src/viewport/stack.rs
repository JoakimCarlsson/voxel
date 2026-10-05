//! An element that paints a base over all its room and other elements pinned to
//! its corners over the base.

use voxel_gui::{
    Element, IntoElement, LayoutContext, Length, PaintContext, Point, Rect, Size, Style,
};

/// A corner of the stack an element is pinned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    /// The top left.
    TopLeft,
    /// The top right.
    TopRight,
    /// The bottom left.
    BottomLeft,
    /// The bottom right.
    BottomRight,
}

/// An element pinned to a corner.
struct Pinned<M> {
    /// The corner.
    corner: Corner,
    /// The element.
    child: Box<dyn Element<M>>,
}

/// A base with elements pinned to its corners.
pub struct Stack<M> {
    /// What fills the stack.
    base: Box<dyn Element<M>>,
    /// What is pinned over it.
    pinned: Vec<Pinned<M>>,
    /// The distance of pinned elements from the edges.
    margin: f32,
}

/// A stack over a base, growing to fill the room it is given.
pub fn stack<M>(base: impl IntoElement<M>, margin: f32) -> Stack<M> {
    Stack {
        base: base.into_element(),
        pinned: Vec::new(),
        margin,
    }
}

impl<M> Stack<M> {
    /// Pins an element to a corner.
    #[must_use]
    pub fn pin(mut self, corner: Corner, child: impl IntoElement<M>) -> Self {
        self.pinned.push(Pinned {
            corner,
            child: child.into_element(),
        });
        self
    }
}

impl<M> Element<M> for Stack<M> {
    /// Fills the room along the stacking axis of the parent.
    fn layout_style(&self) -> Style {
        Style {
            width: Length::Full,
            height: Length::Full,
            flex_grow: 1.0,
            ..Style::default()
        }
    }

    /// The room offered when it is finite, else the base's size.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        if available.width.is_finite() && available.height.is_finite() {
            available
        } else {
            self.base.measure(available, cx)
        }
    }

    /// Paints the base, then each pinned element in its corner.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.base.paint(bounds, cx);
        let room = Size::new(
            (bounds.width() - (self.margin * 2.0)).max(0.0),
            (bounds.height() - (self.margin * 2.0)).max(0.0),
        );
        for pinned in &mut self.pinned {
            let size = pinned.child.measure(room, &mut cx.layout());
            let x = match pinned.corner {
                Corner::TopLeft | Corner::BottomLeft => bounds.left() + self.margin,
                Corner::TopRight | Corner::BottomRight => bounds.right() - self.margin - size.width,
            };
            let y = match pinned.corner {
                Corner::TopLeft | Corner::TopRight => bounds.top() + self.margin,
                Corner::BottomLeft | Corner::BottomRight => {
                    bounds.bottom() - self.margin - size.height
                }
            };
            pinned.child.paint(Rect::new(Point::new(x, y), size), cx);
        }
    }
}
