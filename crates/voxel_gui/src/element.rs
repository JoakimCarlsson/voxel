//! The element tree: what an element is and the two passes it goes through.
//!
//! The tree is rebuilt every frame from the caller's state. An element is
//! measured against the room it is offered and then painted into the bounds
//! its parent gave it; nothing of it survives to the next frame. What does
//! survive lives in the caller's state, in shared cells such as scroll state,
//! and in the [`Gui`](crate::Gui) that routes input to the regions the
//! painting registered.

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crate::behavior::Behavior;
use crate::color::{Fill, Rgba};
use crate::draw::{DrawList, Foreign, RectStyle};
use crate::geometry::{Corners, Point, Rect, Size};
use crate::input::{Clipboard, FocusId};
use crate::region::{FrameSink, PopupInfo, Region};
use crate::style::Style;
use crate::text::{FontStyle, ShapedRun, TextSystem};
use crate::theme::Theme;

/// What an element needs to size itself: the theme and the text system.
pub struct LayoutContext<'a> {
    /// The tokens the frame is built from.
    pub theme: &'a Theme,
    /// Shaping and measurement, cached across frames.
    pub text: &'a mut TextSystem,
}

impl LayoutContext<'_> {
    /// Shapes text, reusing the cached run when there is one.
    pub fn shape(&mut self, text: &str, style: FontStyle) -> Arc<ShapedRun> {
        self.text.shape(text, style)
    }

    /// The size of a line of text.
    pub fn measure_text(&mut self, text: &str, style: FontStyle) -> Size {
        self.text.measure(text, style)
    }
}

/// How the pointer and focus stand towards a region, as of the last event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Interaction {
    /// The pointer is over the region or something painted inside it.
    pub hovered: bool,
    /// The primary button is held on the region.
    pub pressed: bool,
    /// The region has keyboard focus.
    pub focused: bool,
    /// A payload this region accepts is being carried over it.
    pub drop_hovered: bool,
    /// A payload this region accepts is being carried somewhere.
    pub drop_possible: bool,
}

/// What painting may read of the input state.
#[derive(Clone, Default)]
pub struct InputView {
    /// Where the pointer is, if it is over the window.
    pub pointer: Option<Point>,
    /// The regions of the last frame the pointer is in: the topmost one and its
    /// ancestors.
    pub hover_chain: Vec<usize>,
    /// The region the primary button is held on.
    pub pressed: Option<usize>,
    /// The region a payload would drop on.
    pub drop_hover: Option<usize>,
    /// The element with keyboard focus.
    pub focused: Option<FocusId>,
    /// The time of the frame since the program started.
    pub now: Duration,
    /// The clipboard.
    pub clipboard: Clipboard,
    /// The payload being carried, if any.
    pub carried: Option<Rc<dyn Any>>,
}

/// Everything painting has: the theme, text, the draw list and the input.
pub struct PaintContext<'a, M> {
    /// The tokens the frame is built from.
    pub theme: &'a Theme,
    /// Shaping and measurement.
    pub text: &'a mut TextSystem,
    /// Where primitives are written.
    pub list: &'a mut DrawList,
    /// The regions, popups and overlays painted so far.
    pub(crate) sink: &'a mut FrameSink<M>,
    /// The input state.
    input: &'a InputView,
}

impl<'a, M> PaintContext<'a, M> {
    /// A context painting into `list` and registering into `sink`.
    pub(crate) fn new(
        theme: &'a Theme,
        text: &'a mut TextSystem,
        list: &'a mut DrawList,
        sink: &'a mut FrameSink<M>,
        input: &'a InputView,
    ) -> Self {
        Self {
            theme,
            text,
            list,
            sink,
            input,
        }
    }

    /// The layout view of this context.
    pub fn layout(&mut self) -> LayoutContext<'_> {
        LayoutContext {
            theme: self.theme,
            text: self.text,
        }
    }

    /// Shapes text, reusing the cached run when there is one.
    pub fn shape(&mut self, text: &str, style: FontStyle) -> Arc<ShapedRun> {
        self.text.shape(text, style)
    }

    /// The size of a line of text.
    pub fn measure_text(&mut self, text: &str, style: FontStyle) -> Size {
        self.text.measure(text, style)
    }

    /// The window in logical pixels.
    pub fn viewport(&self) -> Rect {
        self.list.viewport()
    }

    /// The clip in force.
    pub fn clip(&self) -> Rect {
        self.list.clip()
    }

    /// Where the pointer is.
    pub fn pointer(&self) -> Option<Point> {
        self.input.pointer
    }

    /// The time of the frame.
    pub fn now(&self) -> Duration {
        self.input.now
    }

    /// The clipboard.
    pub fn clipboard(&self) -> &Clipboard {
        &self.input.clipboard
    }

    /// Whether an element has keyboard focus.
    pub fn is_focused(&self, id: FocusId) -> bool {
        self.input.focused == Some(id)
    }

    /// The payload being carried if it is a `P`.
    pub fn carried<P: 'static>(&self) -> Option<&P> {
        self.input
            .carried
            .as_deref()
            .and_then(|payload| payload.downcast_ref::<P>())
    }

    /// Adds a rectangle with a fill, corners and a border.
    pub fn rect(&mut self, bounds: Rect, style: &RectStyle) {
        self.list.rect(bounds, style);
    }

    /// Adds a square-cornered rectangle.
    pub fn fill_rect(&mut self, bounds: Rect, fill: impl Into<Fill>) {
        self.list.fill_rect(bounds, fill);
    }

    /// Adds the outline of a rectangle.
    pub fn stroke_rect(
        &mut self,
        bounds: Rect,
        color: Rgba,
        width: f32,
        radii: impl Into<Corners>,
    ) {
        self.list.stroke_rect(bounds, color, width, radii);
    }

    /// Adds an antialiased line.
    pub fn line(&mut self, from: Point, to: Point, color: Rgba, width: f32) {
        self.list.line(from, to, color, width);
    }

    /// Adds an antialiased polyline with mitered joins.
    pub fn polyline(&mut self, points: &[Point], color: Rgba, width: f32, closed: bool) {
        self.list.polyline(points, color, width, closed);
    }

    /// Adds a filled circle.
    pub fn circle(&mut self, center: Point, radius: f32, fill: impl Into<Fill>) {
        self.list.circle(center, radius, fill);
    }

    /// Adds the outline of a circle, drawn inside its radius.
    pub fn circle_outline(&mut self, center: Point, radius: f32, color: Rgba, width: f32) {
        self.list.circle_outline(center, radius, color, width);
    }

    /// Adds an antialiased filled triangle.
    pub fn triangle(&mut self, a: Point, b: Point, c: Point, color: Rgba) {
        self.list.triangle(a, b, c, color);
    }

    /// Adds an antialiased filled convex polygon.
    pub fn polygon(&mut self, points: &[Point], color: Rgba) {
        self.list.convex_polygon(points, color);
    }

    /// Adds a texture region stretched over a rectangle and tinted; `uv` is in
    /// normalised texture coordinates.
    pub fn texture(&mut self, bounds: Rect, texture: u64, uv: Rect, tint: Rgba) {
        self.list.texture(bounds, texture, uv, tint);
    }

    /// Adds the recorded geometry of another painter.
    pub fn foreign(&mut self, foreign: &Foreign<'_>) {
        self.list.foreign(foreign);
    }

    /// Adds a shaped run at the top left of its line box.
    pub fn draw_run(&mut self, origin: Point, run: &ShapedRun, color: Rgba) {
        self.list.text(self.text, origin, run, color);
    }

    /// Shapes and adds a line of text; returns the width it took.
    pub fn draw_text(
        &mut self,
        origin: Point,
        content: &str,
        style: FontStyle,
        color: Rgba,
    ) -> f32 {
        let run = self.text.shape(content, style);
        self.list.text(self.text, origin, &run, color);
        run.width
    }

    /// Confines painting to `rect` while `paint` runs.
    pub fn with_clip<R>(&mut self, rect: Rect, paint: impl FnOnce(&mut Self) -> R) -> R {
        self.list.push_clip(rect);
        let result = paint(self);
        self.list.pop_clip();
        result
    }

    /// Paints into a layer over everything of the layers below, detached from
    /// the regions around it, and returns the layer number.
    pub fn with_layer(&mut self, paint: impl FnOnce(&mut Self)) -> u32 {
        let outer = std::mem::take(&mut self.sink.stack);
        let layer = self.list.push_layer();
        paint(self);
        self.list.pop_layer();
        self.sink.stack = outer;
        layer
    }

    /// Registers a region and makes it the parent of regions painted until
    /// [`PaintContext::end_region`]; returns how the input stands towards it.
    pub fn begin_region(&mut self, bounds: Rect, behavior: Behavior<M>) -> Interaction {
        let index = self.sink.regions.len();
        let interaction = self.interaction(index, &behavior);
        let visible = bounds.intersect(self.list.clip());
        self.sink.regions.push(Region {
            bounds: visible,
            full: bounds,
            layer: self.list.layer(),
            parent: self.sink.stack.last().copied(),
            behavior,
        });
        self.sink.stack.push(index);
        interaction
    }

    /// Ends the region begun last.
    pub fn end_region(&mut self) {
        self.sink.stack.pop();
    }

    /// Registers a region with nothing painted inside it.
    pub fn region(&mut self, bounds: Rect, behavior: Behavior<M>) -> Interaction {
        let interaction = self.begin_region(bounds, behavior);
        self.end_region();
        interaction
    }

    /// How the input stands towards the region at `index`.
    fn interaction(&self, index: usize, behavior: &Behavior<M>) -> Interaction {
        let input = self.input;
        let accepts = match (&behavior.drop_target, &input.carried) {
            (Some(target), Some(payload)) => (target.accepts)(payload.as_ref()),
            _ => false,
        };
        Interaction {
            hovered: input.hover_chain.contains(&index),
            pressed: input.pressed == Some(index),
            focused: behavior.focus.is_some() && behavior.focus == input.focused,
            drop_hovered: accepts && input.drop_hover == Some(index),
            drop_possible: accepts,
        }
    }

    /// Records a popup painted this frame.
    pub(crate) fn add_popup(&mut self, popup: PopupInfo<M>) {
        self.sink.overlays.push(popup.rect);
        self.sink.popups.push(popup);
    }

    /// Records an area drawn over the window that the game view must not cover.
    pub fn add_overlay_rect(&mut self, rect: Rect) {
        self.sink.overlays.push(rect);
    }

    /// Asks for a frame at a time even if no event arrives, for a caret to blink.
    pub fn request_wake(&mut self, at: Duration) {
        self.sink.wake = Some(self.sink.wake.map_or(at, |soonest| soonest.min(at)));
    }

    /// Records where the input method window belongs, for the region begun last.
    pub fn set_ime_area(&mut self, area: Rect) {
        if let Some(index) = self.sink.stack.last().copied() {
            self.sink.regions[index].behavior.ime_area = Some(area);
        }
    }
}

/// One node of the tree: measured against an offer, then painted into bounds.
///
/// `M` is the caller's message type. An element never mutates the caller's
/// state; it registers regions while it paints and the [`Gui`](crate::Gui)
/// turns input on them into messages.
pub trait Element<M> {
    /// The style the parent lays this element out with: its lengths, growth and
    /// alignment.
    fn layout_style(&self) -> Style {
        Style::default()
    }

    /// The size this element wants, given the room it is offered. An offer may
    /// be infinite along an axis.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size;

    /// Paints into the bounds the parent decided on.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>);
}

/// Anything that can be a child of a container.
pub trait IntoElement<M> {
    /// Boxes this value as an element.
    fn into_element(self) -> Box<dyn Element<M>>;
}

impl<M, E> IntoElement<M> for E
where
    E: Element<M> + 'static,
{
    /// Boxes the element itself.
    fn into_element(self) -> Box<dyn Element<M>> {
        Box::new(self)
    }
}

impl<M> Element<M> for Box<dyn Element<M>> {
    /// Defers to the boxed element.
    fn layout_style(&self) -> Style {
        (**self).layout_style()
    }

    /// Defers to the boxed element.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        (**self).measure(available, cx)
    }

    /// Defers to the boxed element.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        (**self).paint(bounds, cx);
    }
}

/// An element that takes no room and paints nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Empty;

impl<M> Element<M> for Empty {
    /// Takes no room.
    fn measure(&mut self, _available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        Size::ZERO
    }

    /// Paints nothing.
    fn paint(&mut self, _bounds: Rect, _cx: &mut PaintContext<'_, M>) {}
}
