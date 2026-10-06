//! The collapsing header: a bar with a disclosure arrow that shows or hides a
//! body.
//!
//! The bar can start with an enable checkbox or an icon, end with buttons
//! aligned to its right edge, open a context menu on a secondary click and be
//! dragged and dropped on to reorder a list of sections: it takes the
//! handlers of [`Interactive`] for the bar itself.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::controls::disclosure_glyph;
use crate::div::{Div, v_flex};
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Edges, Point, Rect, Size};
use crate::input::CursorShape;
use crate::paint_kit::{centered_y, draw_glyph, draw_text_at};
use crate::style::{Length, Style, Styled};
use crate::theme::Theme;
use crate::widgets::checkbox;

/// A callback given the new state of a header or its checkbox.
type OnBool<M> = Rc<dyn Fn(bool) -> M>;

/// The bar of a header.
struct HeaderBar<M> {
    /// The words.
    label: String,
    /// Whether the body is shown.
    open: bool,
    /// An icon after the arrow.
    icon: Option<char>,
    /// The enable checkbox, if any.
    leading: Option<Box<dyn Element<M>>>,
    /// Whether the label is drawn dim, as when the section is disabled.
    dim: bool,
    /// The buttons at the right edge, first to last from the right.
    trailing: Vec<Box<dyn Element<M>>>,
    /// What clicking the bar sends, given the new state.
    on_toggle: Option<OnBool<M>>,
    /// What the bar does with input besides toggling.
    behavior: Behavior<M>,
}

impl<M: 'static> Element<M> for HeaderBar<M> {
    /// One control tall, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = if available.width.is_finite() {
            available.width
        } else {
            200.0
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the bar, its arrow, leading item, label and trailing items.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor.get_or_insert(CursorShape::Arrow);
        if let Some(toggle) = self.on_toggle.clone() {
            let next = !self.open;
            behavior.click = Some(Rc::new(move |_| Some(toggle(next))));
        }
        let interaction = cx.begin_region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let fill = if interaction.pressed {
            palette.input_active
        } else if interaction.hovered {
            palette.input_hovered
        } else {
            palette.title_bar
        };
        let radius = theme.metrics.radius;
        if interaction.drop_hovered {
            cx.rect(
                bounds,
                &RectStyle::filled(fill)
                    .rounded(radius)
                    .bordered(1.0, theme.accent),
            );
        } else {
            cx.rect(bounds, &RectStyle::filled(fill).rounded(radius));
        }
        let mut x = bounds.left() + 6.0;
        let arrow = Rect::from_xywh(x, bounds.top(), 14.0, bounds.height());
        draw_glyph(
            cx,
            arrow,
            disclosure_glyph(self.open),
            12.0,
            palette.text_secondary,
        );
        x += 18.0;
        if let Some(leading) = &mut self.leading {
            let size = leading.measure(Size::UNBOUNDED, &mut cx.layout());
            let rect = Rect::new(Point::new(x, centered_y(bounds, size.height)), size);
            leading.paint(rect, cx);
            x += size.width + 6.0;
        }
        if let Some(glyph) = self.icon {
            let slot = Rect::from_xywh(x, bounds.top(), font.line_height, bounds.height());
            draw_glyph(cx, slot, glyph, font.size + 1.0, palette.text_secondary);
            x += font.line_height + 4.0;
        }
        let mut right = bounds.right() - 4.0;
        for item in &mut self.trailing {
            let size = item.measure(Size::UNBOUNDED, &mut cx.layout());
            let rect = Rect::new(
                Point::new(right - size.width, centered_y(bounds, size.height)),
                size,
            );
            item.paint(rect, cx);
            right -= size.width + 2.0;
        }
        let color = if self.dim {
            palette.text_secondary
        } else {
            palette.text
        };
        let label = cx
            .text
            .truncate(&self.label, font, (right - x - 4.0).max(0.0));
        draw_text_at(cx, x, bounds, &label, font, color);
        cx.end_region();
    }
}

/// A bar that shows or hides a body.
pub struct CollapsingHeader<M> {
    /// The bar.
    bar: Option<HeaderBar<M>>,
    /// What is shown while the header is open.
    body: Option<Box<dyn Element<M>>>,
    /// Whether the body is shown.
    open: bool,
    /// The enable checkbox: its value and what toggling it sends.
    check: Option<(bool, OnBool<M>)>,
    /// How the header is sized in its parent.
    style: Style,
    /// What the bar does with input besides toggling.
    behavior: Behavior<M>,
    /// The container of bar and body, built on first use.
    div: Option<Div<M>>,
}

/// A header labelled `label`, open or closed.
pub fn collapsing_header<M>(label: impl Into<String>, open: bool) -> CollapsingHeader<M> {
    CollapsingHeader {
        bar: Some(HeaderBar {
            label: label.into(),
            open,
            icon: None,
            leading: None,
            dim: false,
            trailing: Vec::new(),
            on_toggle: None,
            behavior: Behavior::default(),
        }),
        body: None,
        open,
        check: None,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
        div: None,
    }
}

impl<M> CollapsingHeader<M> {
    /// Applies a change to the bar while it has not been built.
    fn with_bar(mut self, change: impl FnOnce(&mut HeaderBar<M>)) -> Self {
        if let Some(bar) = &mut self.bar {
            change(bar);
        }
        self
    }

    /// Puts an icon after the arrow.
    pub fn icon(self, glyph: char) -> Self {
        self.with_bar(|bar| bar.icon = Some(glyph))
    }

    /// Sends what `build` makes of the new state when the bar is clicked.
    pub fn on_toggle(self, build: impl Fn(bool) -> M + 'static) -> Self {
        self.with_bar(|bar| bar.on_toggle = Some(Rc::new(build)))
    }

    /// Adds an element to the right edge of the bar; the first added is the
    /// rightmost.
    pub fn trailing(self, item: impl IntoElement<M>) -> Self {
        self.with_bar(|bar| bar.trailing.push(item.into_element()))
    }

    /// Shows `child` under the bar while the header is open.
    pub fn body(mut self, child: impl IntoElement<M>) -> Self {
        self.body = Some(child.into_element());
        self
    }

    /// Draws the label dim.
    pub fn dim(self, dim: bool) -> Self {
        self.with_bar(|bar| bar.dim = dim)
    }
}

impl<M: 'static> CollapsingHeader<M> {
    /// Starts the bar with an enable checkbox that sends what `build` makes
    /// of the new value.
    pub fn enable_check(mut self, checked: bool, build: impl Fn(bool) -> M + 'static) -> Self {
        self.check = Some((checked, Rc::new(build)));
        self
    }

    /// Builds the container for a theme.
    fn build(&mut self, theme: &Theme) {
        if self.div.is_some() {
            return;
        }
        let Some(mut bar) = self.bar.take() else {
            return;
        };
        bar.behavior = std::mem::take(&mut self.behavior);
        if let Some((checked, toggle)) = self.check.take() {
            bar.leading = Some(Box::new(
                checkbox::<M>("", checked).on_toggle(move |next| toggle(next)),
            ));
            bar.dim = bar.dim || !checked;
        }
        let mut div = v_flex::<M>().child(bar);
        if self.open
            && let Some(body) = self.body.take()
        {
            div = div.child(
                v_flex::<M>()
                    .padding(Edges::new(
                        theme.metrics.panel_padding,
                        theme.metrics.item_spacing * 0.5,
                        theme.metrics.panel_padding,
                        theme.metrics.item_spacing * 0.5,
                    ))
                    .child(body),
            );
        }
        let own = self.style;
        let style = div.style_mut();
        style.width = own.width;
        style.flex_grow = own.flex_grow;
        style.align_self = own.align_self;
        self.div = Some(div);
    }
}

impl<M> Styled for CollapsingHeader<M> {
    /// How the header is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for CollapsingHeader<M> {
    /// What the bar does with input besides toggling.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M: 'static> Element<M> for CollapsingHeader<M> {
    /// The header's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The bar and, while open, the body.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.build(cx.theme);
        match &mut self.div {
            Some(div) => div.measure(available, cx),
            None => Size::ZERO,
        }
    }

    /// Paints the bar and the body.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.build(cx.theme);
        if let Some(div) = &mut self.div {
            div.paint(bounds, cx);
        }
    }
}
