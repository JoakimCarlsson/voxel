//! Virtualised rows: a list of fixed-height rows that builds and paints only
//! the rows in sight.
//!
//! The list is as tall as all its rows but asks the caller for the elements
//! of just the ones that intersect the clip in force, so a log of a hundred
//! thousand lines costs a screenful. Put it in a
//! [`scroll_area`](crate::scroll_area): the area clips to its window and the
//! list reads that clip to find the rows to build.

use std::ops::Range;

use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Rect, Size};
use crate::style::{Length, Style, Styled};

/// The rows of a list that a window shows.
///
/// `top` and `bottom` are the visible span measured from the top of the list;
/// `overscan` extra rows are included on each side.
pub fn visible_rows(
    top: f32,
    bottom: f32,
    row_height: f32,
    count: usize,
    overscan: usize,
) -> Range<usize> {
    if count == 0 || row_height <= 0.0 || bottom <= top {
        return 0..0;
    }
    let first = (top / row_height).floor().max(0.0) as usize;
    let last = (bottom / row_height).ceil().max(0.0) as usize;
    let first = first.saturating_sub(overscan).min(count);
    let last = last.saturating_add(overscan).min(count);
    first..last.max(first)
}

/// What builds the element of a row.
type BuildRow<M> = Box<dyn FnMut(usize) -> Box<dyn Element<M>>>;

/// A list of fixed-height rows built on demand.
pub struct VirtualList<M> {
    /// How many rows there are.
    count: usize,
    /// The height of every row.
    row_height: f32,
    /// How many rows beyond the window are built.
    overscan: usize,
    /// Builds the element of a row.
    build: BuildRow<M>,
    /// How the list is sized in its parent.
    style: Style,
}

/// A list of `count` rows of `row_height` pixels, each built by `build`.
pub fn virtual_list<M, E>(
    count: usize,
    row_height: f32,
    mut build: impl FnMut(usize) -> E + 'static,
) -> VirtualList<M>
where
    E: IntoElement<M>,
{
    VirtualList {
        count,
        row_height,
        overscan: 0,
        build: Box::new(move |index| build(index).into_element()),
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

impl<M> VirtualList<M> {
    /// Builds `rows` extra rows beyond the window on each side.
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }
}

impl<M> Styled for VirtualList<M> {
    /// How the list is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for VirtualList<M> {
    /// The list's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// As tall as every row together, as wide as the room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 0.0,
        };
        Size::new(width, self.count as f32 * self.row_height)
    }

    /// Builds and paints the rows that intersect the clip.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let clip = cx.clip();
        let rows = visible_rows(
            clip.top() - bounds.top(),
            clip.bottom() - bounds.top(),
            self.row_height,
            self.count,
            self.overscan,
        );
        for index in rows {
            let rect = Rect::from_xywh(
                bounds.left(),
                bounds.top() + index as f32 * self.row_height,
                bounds.width(),
                self.row_height,
            );
            let mut row = (self.build)(index);
            row.measure(rect.size, &mut cx.layout());
            row.paint(rect, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window picks the rows it touches, with overscan, held in range.
    #[test]
    fn window_picks_rows() {
        assert_eq!(visible_rows(0.0, 100.0, 20.0, 1000, 0), 0..5);
        assert_eq!(visible_rows(110.0, 210.0, 20.0, 1000, 0), 5..11);
        assert_eq!(visible_rows(110.0, 210.0, 20.0, 1000, 2), 3..13);
        assert_eq!(visible_rows(0.0, 100.0, 20.0, 3, 2), 0..3);
        assert_eq!(visible_rows(5000.0, 5100.0, 20.0, 10, 0), 10..10);
        assert!(visible_rows(0.0, 0.0, 20.0, 10, 0).is_empty());
        assert!(visible_rows(0.0, 50.0, 20.0, 0, 0).is_empty());
    }
}
