//! The one container: a flex box that stacks children along an axis.
//!
//! Sizing along the stacking axis follows flexbox in passes. Children with a
//! fixed or automatic length are measured first; the room left over is split
//! between the children that grow, by their `flex_grow` (a child `Full` along
//! the axis grows by at least one share); and when the children still do not
//! fit, the ones with `flex_shrink` give up length in proportion. Across the
//! axis a child takes its own length, or the whole cross room when it has none
//! and the container stretches.

use crate::behavior::{Behavior, Interactive};
use crate::draw::RectStyle;
use crate::element::{Element, Interaction, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Axis, Point, Rect, Size};
use crate::style::{Align, Justify, Length, Style, Styled};

/// The tolerance when deciding whether children overflow.
const OVERFLOW_EPSILON: f32 = 0.5;

/// What one measurement found, kept for painting to reuse.
struct Measurement {
    /// The room inside the padding the children were measured against.
    content: Size,
    /// What each child asked for, before its cross size was settled.
    sizes: Vec<Size>,
    /// The size the container reported.
    reported: Size,
}

impl Measurement {
    /// Whether the children would ask for the same again inside `content` when
    /// painted into `bounds`: the room is the same, or it is smaller only
    /// because the container was sized to what the children asked and got
    /// exactly that.
    fn holds_for(&self, content: Size, bounds: Size) -> bool {
        let holds = |now: f32, then: f32, bound: f32, reported: f32| {
            now == then || (now < then && bound == reported)
        };
        holds(
            content.width,
            self.content.width,
            bounds.width,
            self.reported.width,
        ) && holds(
            content.height,
            self.content.height,
            bounds.height,
            self.reported.height,
        )
    }
}

/// A container that stacks its children, paints a background and optionally
/// answers to the pointer and the keyboard.
pub struct Div<M> {
    /// How the container is sized, spaced and filled.
    style: Style,
    /// The children in stacking order.
    children: Vec<Box<dyn Element<M>>>,
    /// What the container does with input.
    behavior: Behavior<M>,
    /// The last measurement.
    measurement: Option<Measurement>,
}

/// An empty container stacking top to bottom.
pub fn div<M>() -> Div<M> {
    Div {
        style: Style::default(),
        children: Vec::new(),
        behavior: Behavior::default(),
        measurement: None,
    }
}

/// An empty container stacking top to bottom.
pub fn v_flex<M>() -> Div<M> {
    div().column()
}

/// An empty container stacking left to right.
pub fn h_flex<M>() -> Div<M> {
    div().row()
}

impl<M> Div<M> {
    /// Appends a child.
    pub fn child(mut self, child: impl IntoElement<M>) -> Self {
        self.children.push(child.into_element());
        self
    }

    /// Appends a child when there is one.
    pub fn maybe_child(self, child: Option<impl IntoElement<M>>) -> Self {
        match child {
            Some(child) => self.child(child),
            None => self,
        }
    }

    /// Appends every child of an iterator.
    pub fn children<I>(mut self, children: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoElement<M>,
    {
        self.children
            .extend(children.into_iter().map(IntoElement::into_element));
        self
    }

    /// The room inside the padding that the children are offered, given the
    /// room the container is offered.
    fn content_offer(&self, available: Size) -> Size {
        let style = &self.style;
        let pick = |length: Length, axis: Axis, room: f32| match length {
            Length::Px(pixels) => style.clamp_length(axis, pixels),
            _ => style.clamp_length(axis, room),
        };
        let width = pick(style.width, Axis::Horizontal, available.width);
        let height = pick(style.height, Axis::Vertical, available.height);
        Size::new(
            (width - style.padding.horizontal()).max(0.0),
            (height - style.padding.vertical()).max(0.0),
        )
    }

    /// Measures the children inside `content`, distributing the room along the
    /// axis; the sizes are what each asked for, cross extent unsettled.
    fn measure_children(&mut self, content: Size, cx: &mut LayoutContext<'_>) -> Vec<Size> {
        let axis = self.style.axis;
        let cross = axis.cross();
        let styles: Vec<Style> = self
            .children
            .iter()
            .map(|child| child.layout_style())
            .collect();
        let count = styles.len();
        let gaps = self.style.gap * count.saturating_sub(1) as f32;
        let main_room = content.along(axis);
        let cross_room = content.across(axis);
        let bounded = main_room.is_finite();
        let weights: Vec<f32> = styles
            .iter()
            .map(|style| if bounded { style.grow_along(axis) } else { 0.0 })
            .collect();
        let mut sizes = vec![Size::ZERO; count];

        for (index, style) in styles.iter().enumerate() {
            if weights[index] > 0.0 {
                continue;
            }
            let mut offer = Size::from_axis(axis, main_room, cross_room);
            if let Length::Px(pixels) = style.length(axis) {
                offer = offer.with_along(axis, style.clamp_length(axis, pixels));
            }
            if let Length::Px(pixels) = style.length(cross) {
                offer = offer.with_across(axis, pixels);
            }
            let mut size = self.children[index].measure(offer, cx);
            let main = match style.length(axis) {
                Length::Px(pixels) => pixels,
                _ => size.along(axis),
            };
            size = size.with_along(axis, style.clamp_length(axis, main));
            sizes[index] = size;
        }

        if bounded {
            let used: f32 = sizes.iter().map(|size| size.along(axis)).sum();
            let leftover = (main_room - used - gaps).max(0.0);
            let total: f32 = weights.iter().sum();
            for (index, style) in styles.iter().enumerate() {
                if weights[index] <= 0.0 {
                    continue;
                }
                let share = style.clamp_length(axis, leftover * weights[index] / total);
                let mut offer = Size::from_axis(axis, share, cross_room);
                if let Length::Px(pixels) = style.length(cross) {
                    offer = offer.with_across(axis, pixels);
                }
                let size = self.children[index].measure(offer, cx);
                sizes[index] = size.with_along(axis, share);
            }
            self.shrink_children(&styles, &mut sizes, main_room - gaps, cross_room, cx);
        }
        sizes
    }

    /// Re-measures the shrinkable children narrower when the children together
    /// are longer than `room`.
    fn shrink_children(
        &mut self,
        styles: &[Style],
        sizes: &mut [Size],
        room: f32,
        cross_room: f32,
        cx: &mut LayoutContext<'_>,
    ) {
        let axis = self.style.axis;
        let total: f32 = sizes.iter().map(|size| size.along(axis)).sum();
        let deficit = total - room;
        if deficit <= OVERFLOW_EPSILON {
            return;
        }
        let weight: f32 = styles.iter().map(|style| style.flex_shrink.max(0.0)).sum();
        if weight <= 0.0 {
            return;
        }
        for (index, style) in styles.iter().enumerate() {
            if style.flex_shrink <= 0.0 {
                continue;
            }
            let current = sizes[index].along(axis);
            let target = style.clamp_length(
                axis,
                (current - deficit * style.flex_shrink / weight).max(0.0),
            );
            let mut offer = Size::from_axis(axis, target, cross_room);
            if let Length::Px(pixels) = style.length(axis.cross()) {
                offer = offer.with_across(axis, pixels);
            }
            let size = self.children[index].measure(offer, cx);
            sizes[index] = size.with_along(axis, size.along(axis).min(target.max(0.0)));
        }
    }

    /// Settles each child's cross extent inside `cross_room`.
    fn settle_cross(&self, styles: &[Style], sizes: &mut [Size], cross_room: f32) {
        let axis = self.style.axis;
        let cross = axis.cross();
        for (style, size) in styles.iter().zip(sizes.iter_mut()) {
            let align = style.align_self.unwrap_or(self.style.align);
            let asked = size.across(axis);
            let length = match style.length(cross) {
                Length::Px(pixels) => pixels,
                Length::Full if cross_room.is_finite() => cross_room,
                Length::Auto if align == Align::Stretch && cross_room.is_finite() => cross_room,
                _ => asked.min(cross_room),
            };
            *size = size.with_across(axis, style.clamp_length(cross, length));
        }
    }

    /// The fill the container paints in a state of the input.
    fn background(&self, interaction: Interaction) -> crate::color::Fill {
        let style = &self.style;
        if interaction.pressed {
            return style
                .active_background
                .or(style.hover_background)
                .unwrap_or(style.background);
        }
        if interaction.hovered {
            return style.hover_background.unwrap_or(style.background);
        }
        style.background
    }

    /// The border colour the container paints in a state of the input.
    fn border_color(&self, interaction: Interaction) -> crate::color::Rgba {
        let style = &self.style;
        if interaction.focused
            && let Some(color) = style.focus_border_color
        {
            return color;
        }
        if interaction.hovered
            && let Some(color) = style.hover_border_color
        {
            return color;
        }
        style.border_color
    }

    /// Whether the container needs a region to exist for its hover or focus
    /// styling, apart from its behaviour.
    fn styled_for_input(&self) -> bool {
        let style = &self.style;
        style.hover_background.is_some()
            || style.active_background.is_some()
            || style.hover_border_color.is_some()
            || style.focus_border_color.is_some()
    }
}

impl<M> Styled for Div<M> {
    /// How the container is sized, spaced and filled.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for Div<M> {
    /// What the container does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M> Element<M> for Div<M> {
    /// The container's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// Measures the children, then the container around them.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let content = self.content_offer(available);
        let sizes = self.measure_children(content, cx);
        let axis = self.style.axis;
        let gaps = self.style.gap * sizes.len().saturating_sub(1) as f32;
        let main = sizes.iter().map(|size| size.along(axis)).sum::<f32>() + gaps;
        let across = sizes
            .iter()
            .map(|size| size.across(axis))
            .fold(0.0, f32::max);
        let intrinsic = Size::from_axis(axis, main, across) + self.style.padding.size();
        let style = &self.style;
        let width = match style.width {
            Length::Px(pixels) => pixels,
            Length::Full if available.width.is_finite() => available.width,
            Length::Full => intrinsic.width,
            Length::Auto => intrinsic.width.min(available.width.max(0.0)),
        };
        let height = match style.height {
            Length::Px(pixels) => pixels,
            Length::Full if available.height.is_finite() => available.height,
            Length::Full | Length::Auto => intrinsic.height,
        };
        let reported = Size::new(
            style.clamp_length(Axis::Horizontal, width),
            style.clamp_length(Axis::Vertical, height),
        );
        self.measurement = Some(Measurement {
            content,
            sizes,
            reported,
        });
        reported
    }

    /// Paints the background, registers the container's region and places and
    /// paints every child.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let behavior = std::mem::take(&mut self.behavior);
        let registered = behavior.is_active() || self.styled_for_input();
        let interaction = if registered {
            cx.begin_region(bounds, behavior)
        } else {
            Interaction::default()
        };

        let style = self.style;
        let background = self.background(interaction);
        let border = self.border_color(interaction);
        if !(background.is_transparent() && (style.border_width <= 0.0 || border.is_transparent()))
        {
            let rect = RectStyle {
                fill: background,
                radii: style.radii,
                border_width: style.border_width,
                border_color: border,
            };
            cx.rect(bounds, &rect);
        }

        let content = bounds.inset_by(style.padding);
        let axis = style.axis;
        let styles: Vec<Style> = self
            .children
            .iter()
            .map(|child| child.layout_style())
            .collect();
        let mut sizes = match self.measurement.take() {
            Some(found) if found.holds_for(content.size, bounds.size) => found.sizes,
            _ => self.measure_children(content.size, &mut cx.layout()),
        };
        self.settle_cross(&styles, &mut sizes, content.size.across(axis));

        let count = sizes.len();
        let gaps = style.gap * count.saturating_sub(1) as f32;
        let used = sizes.iter().map(|size| size.along(axis)).sum::<f32>() + gaps;
        let leftover = (content.size.along(axis) - used).max(0.0);
        let (mut main, spread) = match style.justify {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (leftover * 0.5, 0.0),
            Justify::End => (leftover, 0.0),
            Justify::Between if count > 1 => (0.0, leftover / (count - 1) as f32),
            Justify::Between => (0.0, 0.0),
        };

        let mut paint_children =
            |cx: &mut PaintContext<'_, M>, children: &mut [Box<dyn Element<M>>]| {
                for ((child, size), child_style) in children.iter_mut().zip(&sizes).zip(&styles) {
                    let align = child_style.align_self.unwrap_or(style.align);
                    let room = (content.size.across(axis) - size.across(axis)).max(0.0);
                    let cross = match align {
                        Align::Start | Align::Stretch => 0.0,
                        Align::Center => room * 0.5,
                        Align::End => room,
                    };
                    let origin = match axis {
                        Axis::Horizontal => {
                            Point::new(content.left() + main, content.top() + cross)
                        }
                        Axis::Vertical => Point::new(content.left() + cross, content.top() + main),
                    };
                    child.paint(Rect::new(origin, *size), cx);
                    main += size.along(axis) + style.gap + spread;
                }
            };
        if style.overflow_hidden {
            cx.with_clip(bounds, |cx| paint_children(cx, &mut self.children));
        } else {
            paint_children(cx, &mut self.children);
        }
        if registered {
            cx.end_region();
        }
    }
}
