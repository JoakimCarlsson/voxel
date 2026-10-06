//! Adjusting the behaviour another element registered, and popups that close
//! themselves through shared state.
//!
//! The widgets of this crate compose the text [`Field`](crate::Field) and need
//! hooks it does not expose, such as noticing that focus left it or taking the
//! arrow keys before it does. [`patched`] paints an element and then hands the
//! behaviour of the first region it registered to a closure.

use std::rc::Rc;

use crate::behavior::Behavior;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Rect, Size};
use crate::popup::{Placement, Side, place};
use crate::region::PopupInfo;
use crate::style::Style;

/// What changes a behaviour.
type Patch<M> = Box<dyn FnOnce(&mut Behavior<M>)>;

/// An element whose first registered region is adjusted after it paints.
pub struct Patched<M> {
    /// The element painted.
    child: Box<dyn Element<M>>,
    /// The adjustment, applied once per paint.
    patch: Option<Patch<M>>,
}

/// `child`, with `patch` applied to the first region it registers.
pub fn patched<M>(
    child: impl IntoElement<M>,
    patch: impl FnOnce(&mut Behavior<M>) + 'static,
) -> Patched<M> {
    Patched {
        child: child.into_element(),
        patch: Some(Box::new(patch)),
    }
}

impl<M> Element<M> for Patched<M> {
    /// The child's own style.
    fn layout_style(&self) -> Style {
        self.child.layout_style()
    }

    /// Whatever the child measures to.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.child.measure(available, cx)
    }

    /// Paints the child, then adjusts the region it registered first.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let first = cx.sink.regions.len();
        self.child.paint(bounds, cx);
        if let (Some(patch), Some(region)) = (self.patch.take(), cx.sink.regions.get_mut(first)) {
            patch(&mut region.behavior);
        }
    }
}

/// What dismissing a dropdown does.
pub(crate) type Dismiss<M> = Rc<dyn Fn() -> Option<M>>;

/// Paints `child` in a layer over the window against `anchor`, dismissed by a
/// press outside it (the anchor excepted) or by Escape. Returns the area it
/// took.
pub(crate) fn paint_dropdown<M>(
    cx: &mut PaintContext<'_, M>,
    child: &mut dyn Element<M>,
    anchor: Rect,
    side: Side,
    min_width: f32,
    on_dismiss: Dismiss<M>,
) -> Rect {
    let window = cx.viewport();
    let offer = Size::new(window.width() - 8.0, window.height() - 8.0);
    let measured = child.measure(offer, &mut cx.layout());
    let size = Size::new(measured.width.max(min_width), measured.height);
    let rect = place(Placement::Beside(anchor, side), size, window);
    let layer = cx.with_layer(|cx| {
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
        on_dismiss: Some(on_dismiss),
        modal: false,
        ignore: Some(anchor),
    });
    rect
}
