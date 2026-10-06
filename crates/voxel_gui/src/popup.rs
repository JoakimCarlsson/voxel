//! Popups: elements painted over the whole window in a layer of their own.
//!
//! A popup takes no room in the tree that holds it. It is measured as nothing
//! and painted at a place of its own choosing, kept inside the window, in a
//! layer above everything painted before it. While it is open it can be
//! dismissed by a press outside it or by Escape, which the [`Gui`](crate::Gui)
//! turns into the message the popup was given; a press outside is swallowed so
//! it does not also click what lies under it.

use std::rc::Rc;

use crate::behavior::Behavior;
use crate::color::Rgba;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::region::PopupInfo;
use crate::style::Style;

/// How close to the edge of the window a popup comes.
const MARGIN: f32 = 4.0;

/// Which side of an anchor a popup opens on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    /// Under the anchor, left edges aligned.
    Below,
    /// Over the anchor, left edges aligned.
    Above,
    /// Beside the anchor on its right, tops aligned.
    Right,
    /// Beside the anchor on its left, tops aligned.
    Left,
}

/// Where a popup goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// With its top left corner at a point, moved to stay in the window.
    At(Point),
    /// Against a rectangle on one side, flipping to the other side when it
    /// does not fit.
    Beside(Rect, Side),
    /// In the middle of the window.
    Center,
}

/// The rectangle a popup of `size` takes in a window for a placement.
pub fn place(placement: Placement, size: Size, window: Rect) -> Rect {
    let area = window.inset(MARGIN);
    let fit = |origin: Point| {
        let x = origin.x.min(area.right() - size.width).max(area.left());
        let y = origin.y.min(area.bottom() - size.height).max(area.top());
        Rect::new(Point::new(x, y), size)
    };
    match placement {
        Placement::At(point) => fit(point),
        Placement::Center => fit(Point::new(
            window.center().x - size.width * 0.5,
            window.center().y - size.height * 0.5,
        )),
        Placement::Beside(anchor, side) => {
            let below = Point::new(anchor.left(), anchor.bottom());
            let above = Point::new(anchor.left(), anchor.top() - size.height);
            let right = Point::new(anchor.right(), anchor.top());
            let left = Point::new(anchor.left() - size.width, anchor.top());
            match side {
                Side::Below if below.y + size.height > area.bottom() && above.y >= area.top() => {
                    fit(above)
                }
                Side::Below => fit(below),
                Side::Above if above.y < area.top() && below.y + size.height <= area.bottom() => {
                    fit(below)
                }
                Side::Above => fit(above),
                Side::Right if right.x + size.width > area.right() && left.x >= area.left() => {
                    fit(left)
                }
                Side::Right => fit(right),
                Side::Left if left.x < area.left() && right.x + size.width <= area.right() => {
                    fit(right)
                }
                Side::Left => fit(left),
            }
        }
    }
}

/// An element painted over the window at a place of its own.
pub struct Popup<M> {
    /// Where it goes.
    placement: Placement,
    /// What it holds.
    child: Box<dyn Element<M>>,
    /// What dismissing it sends; a popup without one stays until the caller
    /// stops building it.
    on_dismiss: Option<Rc<dyn Fn() -> Option<M>>>,
    /// Whether the pointer cannot reach anything under it.
    modal: bool,
    /// The colour the window behind a modal popup is dimmed with.
    scrim: Option<Rgba>,
    /// An area a press does not dismiss the popup from.
    ignore: Option<Rect>,
    /// The least width of the popup, for matching an anchor's width.
    min_width: f32,
}

/// `child`, painted over the window at a point.
pub fn popup<M>(at: Point, child: impl IntoElement<M>) -> Popup<M> {
    Popup::new(Placement::At(at), child)
}

impl<M> Popup<M> {
    /// A popup at a placement.
    pub fn new(placement: Placement, child: impl IntoElement<M>) -> Self {
        Self {
            placement,
            child: child.into_element(),
            on_dismiss: None,
            modal: false,
            scrim: None,
            ignore: None,
            min_width: 0.0,
        }
    }

    /// Sends `message` when a press outside the popup or Escape dismisses it.
    pub fn on_dismiss(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_dismiss_with(move || message.clone())
    }

    /// Sends what `build` makes when a press outside the popup or Escape
    /// dismisses it.
    pub fn on_dismiss_with(mut self, build: impl Fn() -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(move || Some(build())));
        self
    }

    /// Stops the pointer reaching anything under the popup.
    pub fn modal(mut self) -> Self {
        self.modal = true;
        self
    }

    /// Dims the window behind the popup, and makes it modal.
    pub fn scrim(mut self, color: Rgba) -> Self {
        self.modal = true;
        self.scrim = Some(color);
        self
    }

    /// Keeps a press inside `area`, such as the control that opened the popup,
    /// from dismissing it.
    pub fn ignore_press_in(mut self, area: Rect) -> Self {
        self.ignore = Some(area);
        self
    }

    /// Makes the popup at least `width` wide.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Paints the popup into the window.
    fn paint_popup(&mut self, cx: &mut PaintContext<'_, M>) {
        let window = cx.viewport();
        let offer = Size::new(
            window.width() - MARGIN * 2.0,
            window.height() - MARGIN * 2.0,
        );
        let measured = self.child.measure(offer, &mut cx.layout());
        let size = Size::new(measured.width.max(self.min_width), measured.height);
        let rect = place(self.placement, size, window);
        let modal = self.modal;
        let scrim = self.scrim;
        let child = &mut self.child;
        let layer = cx.with_layer(|cx| {
            if modal {
                if let Some(color) = scrim {
                    cx.fill_rect(window, color);
                }
                cx.region(
                    window,
                    Behavior {
                        opaque: true,
                        ..Behavior::default()
                    },
                );
            }
            cx.begin_region(
                rect,
                Behavior {
                    opaque: true,
                    ..Behavior::default()
                },
            );
            child.paint(rect, cx);
            cx.end_region();
        });
        cx.add_popup(PopupInfo {
            layer,
            rect,
            on_dismiss: self.on_dismiss.clone(),
            modal,
            ignore: self.ignore,
        });
    }
}

impl<M> Element<M> for Popup<M> {
    /// A popup is laid out as nothing; it is placed, not stacked.
    fn layout_style(&self) -> Style {
        Style::default()
    }

    /// Takes no room from the tree around it.
    fn measure(&mut self, _available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        Size::ZERO
    }

    /// Paints the popup in a layer over the window.
    fn paint(&mut self, _bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.paint_popup(cx);
    }
}

/// An element with a popup opening against it.
pub struct Anchored<M> {
    /// The element the popup opens against.
    anchor: Box<dyn Element<M>>,
    /// The side of the anchor the popup opens on.
    side: Side,
    /// The popup, while it is open.
    popup: Option<Popup<M>>,
}

/// `anchor`, with `popup` open against its `side` when there is one.
///
/// The popup's own placement is replaced by the anchor's bounds as painted.
pub fn anchored<M>(
    anchor: impl IntoElement<M>,
    side: Side,
    popup: Option<Popup<M>>,
) -> Anchored<M> {
    Anchored {
        anchor: anchor.into_element(),
        side,
        popup,
    }
}

impl<M> Element<M> for Anchored<M> {
    /// Laid out as the anchor is.
    fn layout_style(&self) -> Style {
        self.anchor.layout_style()
    }

    /// Whatever the anchor measures to.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.anchor.measure(available, cx)
    }

    /// Paints the anchor, then the popup against it.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.anchor.paint(bounds, cx);
        if let Some(popup) = &mut self.popup {
            popup.placement = Placement::Beside(bounds, self.side);
            if matches!(self.side, Side::Below | Side::Above) {
                popup.min_width = popup.min_width.max(bounds.width());
            }
            popup.paint_popup(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 400 by 300 window the placements are tested in.
    fn window() -> Rect {
        Rect::from_xywh(0.0, 0.0, 400.0, 300.0)
    }

    /// A point placement is kept inside the margin.
    #[test]
    fn at_is_clamped_into_the_window() {
        let size = Size::new(100.0, 50.0);
        assert_eq!(
            place(Placement::At(Point::new(10.0, 10.0)), size, window()).origin,
            Point::new(10.0, 10.0)
        );
        let far = place(Placement::At(Point::new(390.0, 290.0)), size, window());
        assert_eq!(far.origin, Point::new(296.0, 246.0));
        let near = place(Placement::At(Point::new(-5.0, -5.0)), size, window());
        assert_eq!(near.origin, Point::new(4.0, 4.0));
    }

    /// A popup below an anchor flips above when there is no room.
    #[test]
    fn below_flips_above() {
        let size = Size::new(80.0, 100.0);
        let roomy = Rect::from_xywh(20.0, 20.0, 60.0, 20.0);
        assert_eq!(
            place(Placement::Beside(roomy, Side::Below), size, window()).top(),
            40.0
        );
        let low = Rect::from_xywh(20.0, 260.0, 60.0, 20.0);
        assert_eq!(
            place(Placement::Beside(low, Side::Below), size, window()).bottom(),
            260.0
        );
    }

    /// A popup beside an anchor flips to its left at the right edge.
    #[test]
    fn right_flips_left() {
        let size = Size::new(100.0, 50.0);
        let anchor = Rect::from_xywh(330.0, 20.0, 60.0, 20.0);
        let placed = place(Placement::Beside(anchor, Side::Right), size, window());
        assert_eq!(placed.right(), 330.0);
        let inner = Rect::from_xywh(20.0, 20.0, 60.0, 20.0);
        assert_eq!(
            place(Placement::Beside(inner, Side::Right), size, window()).left(),
            80.0
        );
    }

    /// Center puts the popup in the middle.
    #[test]
    fn center_is_centered() {
        let placed = place(Placement::Center, Size::new(100.0, 100.0), window());
        assert_eq!(placed.center(), window().center());
    }
}
