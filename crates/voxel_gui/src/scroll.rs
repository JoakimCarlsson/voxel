//! Scrolling: the offset of an area, the element that shows its child through
//! a window, and the scrollbars that go with it.
//!
//! Scrolling is state of the area, not of the window: the content is laid out
//! as large as it wants and painted shifted by the offset, clipped to the area.
//! The state lives in a [`ScrollHandle`] shared with the caller, so the caller
//! can read or set the offset and the area can write back the extents it found.
//! A wheel turned over the area is routed by the [`Gui`](crate::Gui) to the
//! deepest scrollable under the pointer that can still move that way.

use std::cell::Cell;
use std::rc::Rc;

use crate::behavior::Behavior;
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::input::{CursorShape, DragEvent, DragPhase, ModifiersExt, Response, WheelEvent};
use crate::style::{Length, Style, Styled};

/// The offset of a scrollable area and the extents it is clamped against.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollState {
    /// How far the content is shifted up and left.
    pub offset: Point,
    /// The size of the content as of the last frame.
    pub content: Size,
    /// The size of the window the content is seen through.
    pub viewport: Size,
}

impl ScrollState {
    /// A state scrolled to `offset`, held against the content once a frame has
    /// painted it.
    pub fn at(offset: Point) -> Self {
        Self {
            offset,
            ..Self::default()
        }
    }

    /// The furthest the offset can go on each axis.
    pub fn max_offset(&self) -> Point {
        Point::new(
            (self.content.width - self.viewport.width).max(0.0),
            (self.content.height - self.viewport.height).max(0.0),
        )
    }

    /// Holds the offset between the start and the end of the content.
    pub fn clamp(&mut self) {
        let max = self.max_offset();
        self.offset = Point::new(
            self.offset.x.clamp(0.0, max.x),
            self.offset.y.clamp(0.0, max.y),
        );
    }

    /// Records the extents and holds the offset against them.
    pub fn set_extents(&mut self, viewport: Size, content: Size) {
        self.viewport = viewport;
        self.content = content;
        self.clamp();
    }

    /// Moves the offset by `dx` and `dy`; true when it moved.
    pub fn scroll_by(&mut self, dx: f32, dy: f32) -> bool {
        let before = self.offset;
        self.offset = Point::new(self.offset.x + dx, self.offset.y + dy);
        self.clamp();
        self.offset != before
    }

    /// Sets the offset, held against the extents.
    pub fn set_offset(&mut self, offset: Point) {
        self.offset = offset;
        self.clamp();
    }

    /// Scrolls just far enough to show a rectangle given in content
    /// coordinates, with `margin` to spare; true when it moved.
    pub fn reveal(&mut self, rect: Rect, margin: f32) -> bool {
        let before = self.offset;
        let reveal = |offset: f32, start: f32, end: f32, view: f32| {
            if start - margin < offset {
                start - margin
            } else if end + margin > offset + view {
                end + margin - view
            } else {
                offset
            }
        };
        self.offset = Point::new(
            reveal(
                self.offset.x,
                rect.left(),
                rect.right(),
                self.viewport.width,
            ),
            reveal(
                self.offset.y,
                rect.top(),
                rect.bottom(),
                self.viewport.height,
            ),
        );
        self.clamp();
        self.offset != before
    }

    /// Whether the content is taller than the window.
    pub fn scrolls_vertically(&self) -> bool {
        self.content.height > self.viewport.height + 0.5
    }

    /// Whether the content is wider than the window.
    pub fn scrolls_horizontally(&self) -> bool {
        self.content.width > self.viewport.width + 0.5
    }
}

/// The state of one scrollable area, shared between the caller and the area.
pub type ScrollHandle = Rc<Cell<ScrollState>>;

/// A fresh state scrolled to the start.
pub fn scroll_state() -> ScrollHandle {
    Rc::new(Cell::new(ScrollState::default()))
}

/// Which directions an area scrolls in.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollAxes {
    /// Up and down.
    #[default]
    Vertical,
    /// Left and right.
    Horizontal,
    /// Both.
    Both,
}

impl ScrollAxes {
    /// Whether the area scrolls up and down.
    pub fn vertical(self) -> bool {
        self != Self::Horizontal
    }

    /// Whether the area scrolls left and right.
    pub fn horizontal(self) -> bool {
        self != Self::Vertical
    }
}

/// An area that shows its child through a window, scrolled by a [`ScrollState`].
pub struct ScrollArea<M> {
    /// The scroll state.
    state: ScrollHandle,
    /// Which directions it scrolls in.
    axes: ScrollAxes,
    /// Whether scrollbars are drawn.
    bars: bool,
    /// How the area is sized in its parent.
    style: Style,
    /// What is scrolled.
    child: Box<dyn Element<M>>,
}

/// `child`, scrolled by `state` vertically inside whatever room it is given.
pub fn scroll_area<M>(state: ScrollHandle, child: impl IntoElement<M>) -> ScrollArea<M> {
    ScrollArea {
        state,
        axes: ScrollAxes::Vertical,
        bars: true,
        style: Style {
            width: Length::Full,
            height: Length::Full,
            ..Style::default()
        },
        child: child.into_element(),
    }
}

impl<M> ScrollArea<M> {
    /// Sets the directions the area scrolls in.
    pub fn axes(mut self, axes: ScrollAxes) -> Self {
        self.axes = axes;
        self
    }

    /// Scrolls left and right as well as up and down.
    pub fn both(self) -> Self {
        self.axes(ScrollAxes::Both)
    }

    /// Scrolls left and right only.
    pub fn horizontal(self) -> Self {
        self.axes(ScrollAxes::Horizontal)
    }

    /// Hides the scrollbars; the wheel still scrolls.
    pub fn no_bars(mut self) -> Self {
        self.bars = false;
        self
    }
}

impl<M> Styled for ScrollArea<M> {
    /// How the area is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// A scrollbar's geometry on one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    /// The track the thumb slides in.
    track: Rect,
    /// The thumb.
    thumb: Rect,
    /// How many pixels of content one pixel of thumb travel is worth.
    ratio: f32,
}

/// The geometry of a bar along a track for a viewport, content and offset
/// along the same axis; `vertical` picks the axis.
fn bar_geometry(
    track: Rect,
    vertical: bool,
    viewport: f32,
    content: f32,
    offset: f32,
    minimum: f32,
) -> Bar {
    let length = if vertical {
        track.height()
    } else {
        track.width()
    };
    let thumb_length = (length * viewport / content.max(1.0)).clamp(minimum.min(length), length);
    let travel = (length - thumb_length).max(0.0);
    let scrollable = (content - viewport).max(0.0);
    let position = if scrollable > 0.0 {
        travel * (offset / scrollable)
    } else {
        0.0
    };
    let thumb = if vertical {
        Rect::from_xywh(
            track.left(),
            track.top() + position,
            track.width(),
            thumb_length,
        )
    } else {
        Rect::from_xywh(
            track.left() + position,
            track.top(),
            thumb_length,
            track.height(),
        )
    };
    let ratio = if travel > 0.0 {
        scrollable / travel
    } else {
        0.0
    };
    Bar {
        track,
        thumb,
        ratio,
    }
}

impl<M: 'static> ScrollArea<M> {
    /// Registers and paints one scrollbar.
    fn paint_bar(&self, bar: Bar, vertical: bool, cx: &mut PaintContext<'_, M>) {
        let state = self.state.clone();
        let grab = Rc::new(Cell::new(0.0_f32));
        let handler = move |event: DragEvent| {
            let along = |point: Point| if vertical { point.y } else { point.x };
            if event.phase == DragPhase::Start {
                let thumb_start = along(bar.thumb.origin);
                let thumb_length = if vertical {
                    bar.thumb.height()
                } else {
                    bar.thumb.width()
                };
                let pressed = along(event.start);
                let inside = pressed >= thumb_start && pressed < thumb_start + thumb_length;
                grab.set(if inside {
                    pressed - thumb_start
                } else {
                    thumb_length * 0.5
                });
            }
            if event.phase == DragPhase::End || event.phase == DragPhase::Cancel {
                return None;
            }
            let track_start = along(bar.track.origin);
            let target = (along(event.position) - grab.get() - track_start) * bar.ratio;
            let mut current = state.get();
            let offset = current.offset;
            current.set_offset(if vertical {
                Point::new(offset.x, target)
            } else {
                Point::new(target, offset.y)
            });
            state.set(current);
            None
        };
        let behavior = Behavior {
            drag: Some(Rc::new(handler)),
            drag_threshold: Some(0.0),
            cursor: Some(CursorShape::Arrow),
            opaque: true,
            ..Behavior::default()
        };
        let interaction = cx.region(bar.track, behavior);
        let palette = cx.theme.palette;
        let radius =
            (bar.thumb.width().min(bar.thumb.height()) * 0.5).min(cx.theme.metrics.radius * 2.0);
        if interaction.hovered || interaction.pressed {
            cx.fill_rect(bar.track, palette.window_background.alpha(0.6));
        }
        let color = if interaction.pressed {
            palette.text_disabled
        } else if interaction.hovered {
            palette.text_disabled.alpha(0.8)
        } else {
            palette.input_hovered
        };
        cx.rect(
            bar.thumb.inset(1.0),
            &RectStyle::filled(color).rounded(radius),
        );
    }
}

impl<M: 'static> Element<M> for ScrollArea<M> {
    /// The area's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered, or a fixed length: the content scrolls rather than
    /// grows the area.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let pick = |length: Length, room: f32| match length {
            Length::Px(pixels) => Some(pixels),
            _ if room.is_finite() => Some(room),
            _ => None,
        };
        match (
            pick(self.style.width, available.width),
            pick(self.style.height, available.height),
        ) {
            (Some(width), Some(height)) => Size::new(width, height),
            _ => self.child.measure(available, cx),
        }
    }

    /// Paints the child at the scrolled offset, clipped to the area, and the
    /// scrollbars over it.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let axes = self.axes;
        let offer = Size::new(
            if axes.horizontal() {
                f32::INFINITY
            } else {
                bounds.width()
            },
            if axes.vertical() {
                bounds.height()
            } else {
                f32::INFINITY
            },
        );
        let measured = self.child.measure(offer, &mut cx.layout());
        let content = Size::new(
            if axes.horizontal() {
                measured.width.max(bounds.width())
            } else {
                bounds.width()
            },
            if axes.vertical() {
                measured.height.max(bounds.height())
            } else {
                bounds.height()
            },
        );
        let mut state = self.state.get();
        state.set_extents(bounds.size, content);
        self.state.set(state);

        let handle = self.state.clone();
        let wheel = move |event: &WheelEvent| {
            let mut current = handle.get();
            let (mut dx, mut dy) = (-event.delta.x, -event.delta.y);
            if event.modifiers.shift() && axes == ScrollAxes::Horizontal {
                dx = dy;
                dy = 0.0;
            }
            if !axes.horizontal() {
                dx = 0.0;
            }
            if !axes.vertical() {
                dy = 0.0;
            }
            let moved = current.scroll_by(dx, dy);
            handle.set(current);
            if moved {
                Response::Consumed
            } else {
                Response::Ignored
            }
        };
        let behavior = Behavior {
            wheel: Some(Rc::new(wheel)),
            ..Behavior::default()
        };
        cx.begin_region(bounds, behavior);
        let origin = Point::new(
            bounds.left() - state.offset.x,
            bounds.top() - state.offset.y,
        );
        cx.with_clip(bounds, |cx| {
            self.child.paint(Rect::new(origin, content), cx);
        });
        cx.end_region();

        if !self.bars {
            return;
        }
        let thickness = cx.theme.metrics.scrollbar;
        let minimum = cx.theme.metrics.scrollbar_thumb_min;
        let show_vertical = axes.vertical() && state.scrolls_vertically();
        let show_horizontal = axes.horizontal() && state.scrolls_horizontally();
        if show_vertical {
            let reserved = if show_horizontal { thickness } else { 0.0 };
            let track = Rect::from_xywh(
                bounds.right() - thickness,
                bounds.top(),
                thickness,
                bounds.height() - reserved,
            );
            let bar = bar_geometry(
                track,
                true,
                bounds.height() - reserved,
                content.height,
                state.offset.y,
                minimum,
            );
            self.paint_bar(bar, true, cx);
        }
        if show_horizontal {
            let reserved = if show_vertical { thickness } else { 0.0 };
            let track = Rect::from_xywh(
                bounds.left(),
                bounds.bottom() - thickness,
                bounds.width() - reserved,
                thickness,
            );
            let bar = bar_geometry(
                track,
                false,
                bounds.width() - reserved,
                content.width,
                state.offset.x,
                minimum,
            );
            self.paint_bar(bar, false, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state with a 100 by 400 viewport over 100 by 1000 content.
    fn state() -> ScrollState {
        let mut state = ScrollState::default();
        state.set_extents(Size::new(100.0, 400.0), Size::new(100.0, 1000.0));
        state
    }

    /// The offset is held between the start and the end.
    #[test]
    fn offset_is_clamped() {
        let mut state = state();
        assert!(state.scroll_by(0.0, 50.0));
        assert_eq!(state.offset.y, 50.0);
        assert!(state.scroll_by(0.0, 10_000.0));
        assert_eq!(state.offset.y, 600.0);
        assert!(!state.scroll_by(0.0, 1.0));
        assert!(state.scroll_by(0.0, -10_000.0));
        assert_eq!(state.offset.y, 0.0);
        assert!(!state.scroll_by(5.0, 0.0));
    }

    /// Shrinking the content pulls the offset back.
    #[test]
    fn shrinking_content_reclamps() {
        let mut state = state();
        state.set_offset(Point::new(0.0, 600.0));
        state.set_extents(Size::new(100.0, 400.0), Size::new(100.0, 450.0));
        assert_eq!(state.offset.y, 50.0);
    }

    /// Revealing scrolls the minimum distance.
    #[test]
    fn reveal_moves_minimally() {
        let mut state = state();
        assert!(!state.reveal(Rect::from_xywh(0.0, 100.0, 50.0, 20.0), 0.0));
        assert!(state.reveal(Rect::from_xywh(0.0, 500.0, 50.0, 20.0), 0.0));
        assert_eq!(state.offset.y, 120.0);
        assert!(state.reveal(Rect::from_xywh(0.0, 10.0, 50.0, 20.0), 4.0));
        assert_eq!(state.offset.y, 6.0);
    }

    /// The thumb is proportional and travels the track.
    #[test]
    fn bar_geometry_is_proportional() {
        let track = Rect::from_xywh(90.0, 0.0, 10.0, 400.0);
        let top = bar_geometry(track, true, 400.0, 1000.0, 0.0, 20.0);
        assert_eq!(top.thumb.height(), 160.0);
        assert_eq!(top.thumb.top(), 0.0);
        let end = bar_geometry(track, true, 400.0, 1000.0, 600.0, 20.0);
        assert!((end.thumb.bottom() - 400.0).abs() < 1e-3);
        assert!((end.ratio - 600.0 / 240.0).abs() < 1e-3);
        let tiny = bar_geometry(track, true, 400.0, 100_000.0, 0.0, 20.0);
        assert_eq!(tiny.thumb.height(), 20.0);
    }
}
