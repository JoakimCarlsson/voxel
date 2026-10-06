//! The style layout and painting read, and the chainable setters elements
//! expose it through.

use crate::color::{Fill, Rgba};
use crate::geometry::{Axis, Corners, Edges};

/// How long an element is along an axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    /// As long as its content, within the room offered.
    #[default]
    Auto,
    /// A fixed number of logical pixels.
    Px(f32),
    /// All the room offered; along the stacking axis of a container, a share of
    /// what the other children leave.
    Full,
}

/// Where children sit across the stacking axis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Align {
    /// At the start of the cross axis.
    Start,
    /// Centred on the cross axis.
    Center,
    /// At the end of the cross axis.
    End,
    /// Filling the cross axis when they have no length of their own.
    #[default]
    Stretch,
}

/// How children are spread along the stacking axis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Justify {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed in the middle.
    Center,
    /// Packed at the end.
    End,
    /// The leftover room divided between the children.
    Between,
}

/// Everything layout and painting need to know about one element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// The axis children stack along.
    pub axis: Axis,
    /// The width.
    pub width: Length,
    /// The height.
    pub height: Length,
    /// The narrowest the element is laid out.
    pub min_width: Option<f32>,
    /// The shortest the element is laid out.
    pub min_height: Option<f32>,
    /// The widest the element is laid out.
    pub max_width: Option<f32>,
    /// The tallest the element is laid out.
    pub max_height: Option<f32>,
    /// The share of the room left over along the parent's stacking axis; zero
    /// does not grow.
    pub flex_grow: f32,
    /// How readily the element gives up length along the parent's axis when
    /// its siblings do not fit; zero never shrinks.
    pub flex_shrink: f32,
    /// Where this element sits across its parent's axis, instead of the
    /// parent's alignment.
    pub align_self: Option<Align>,
    /// The space between the border and the children.
    pub padding: Edges,
    /// The space between children.
    pub gap: f32,
    /// Where children sit across the stacking axis.
    pub align: Align,
    /// How children are spread along the stacking axis.
    pub justify: Justify,
    /// The fill behind the children.
    pub background: Fill,
    /// The fill while the pointer is over the element.
    pub hover_background: Option<Fill>,
    /// The fill while the pointer is held on the element.
    pub active_background: Option<Fill>,
    /// The border width, drawn inside the bounds.
    pub border_width: f32,
    /// The border colour.
    pub border_color: Rgba,
    /// The border colour while the pointer is over the element.
    pub hover_border_color: Option<Rgba>,
    /// The border colour while the element has keyboard focus.
    pub focus_border_color: Option<Rgba>,
    /// The corner radii.
    pub radii: Corners,
    /// Whether the children are clipped to the bounds.
    pub overflow_hidden: bool,
}

impl Default for Style {
    /// A vertical, content-sized, transparent element with stretched children.
    fn default() -> Self {
        Self {
            axis: Axis::Vertical,
            width: Length::Auto,
            height: Length::Auto,
            min_width: None,
            min_height: None,
            max_width: None,
            max_height: None,
            flex_grow: 0.0,
            flex_shrink: 0.0,
            align_self: None,
            padding: Edges::ZERO,
            gap: 0.0,
            align: Align::Stretch,
            justify: Justify::Start,
            background: Fill::NONE,
            hover_background: None,
            active_background: None,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
            hover_border_color: None,
            focus_border_color: None,
            radii: Corners::ZERO,
            overflow_hidden: false,
        }
    }
}

impl Style {
    /// The length along an axis.
    pub fn length(&self, axis: Axis) -> Length {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    /// The smallest allowed length along an axis.
    pub fn min_length(&self, axis: Axis) -> Option<f32> {
        match axis {
            Axis::Horizontal => self.min_width,
            Axis::Vertical => self.min_height,
        }
    }

    /// The largest allowed length along an axis.
    pub fn max_length(&self, axis: Axis) -> Option<f32> {
        match axis {
            Axis::Horizontal => self.max_width,
            Axis::Vertical => self.max_height,
        }
    }

    /// A length along an axis held within the minimum and maximum.
    pub fn clamp_length(&self, axis: Axis, length: f32) -> f32 {
        let capped = self.max_length(axis).map_or(length, |max| length.min(max));
        self.min_length(axis).map_or(capped, |min| capped.max(min))
    }

    /// How much of the leftover room the element takes along an axis: its
    /// `flex_grow`, or one when it is `Full` along the axis and has none.
    pub fn grow_along(&self, axis: Axis) -> f32 {
        match self.length(axis) {
            Length::Full => self.flex_grow.max(1.0),
            _ => self.flex_grow.max(0.0),
        }
    }
}

/// The setters every styled element has, chained by value.
///
/// An element gets the whole vocabulary by returning its [`Style`] from
/// [`Styled::style_mut`]. Lengths are logical pixels.
pub trait Styled: Sized {
    /// The style being built.
    fn style_mut(&mut self) -> &mut Style;

    /// Stacks children left to right.
    fn row(mut self) -> Self {
        self.style_mut().axis = Axis::Horizontal;
        self
    }

    /// Stacks children top to bottom.
    fn column(mut self) -> Self {
        self.style_mut().axis = Axis::Vertical;
        self
    }

    /// Pads every side.
    fn p(mut self, amount: f32) -> Self {
        self.style_mut().padding = Edges::all(amount);
        self
    }

    /// Pads the left and right.
    fn px(mut self, amount: f32) -> Self {
        let padding = &mut self.style_mut().padding;
        padding.left = amount;
        padding.right = amount;
        self
    }

    /// Pads the top and bottom.
    fn py(mut self, amount: f32) -> Self {
        let padding = &mut self.style_mut().padding;
        padding.top = amount;
        padding.bottom = amount;
        self
    }

    /// Pads the left.
    fn pl(mut self, amount: f32) -> Self {
        self.style_mut().padding.left = amount;
        self
    }

    /// Pads the right.
    fn pr(mut self, amount: f32) -> Self {
        self.style_mut().padding.right = amount;
        self
    }

    /// Pads the top.
    fn pt(mut self, amount: f32) -> Self {
        self.style_mut().padding.top = amount;
        self
    }

    /// Pads the bottom.
    fn pb(mut self, amount: f32) -> Self {
        self.style_mut().padding.bottom = amount;
        self
    }

    /// Pads by exact edges.
    fn padding(mut self, edges: Edges) -> Self {
        self.style_mut().padding = edges;
        self
    }

    /// Spaces the children.
    fn gap(mut self, amount: f32) -> Self {
        self.style_mut().gap = amount;
        self
    }

    /// Fixes the width.
    fn w(mut self, width: f32) -> Self {
        self.style_mut().width = Length::Px(width);
        self
    }

    /// Fixes the height.
    fn h(mut self, height: f32) -> Self {
        self.style_mut().height = Length::Px(height);
        self
    }

    /// Fixes the width and the height.
    fn size(self, width: f32, height: f32) -> Self {
        self.w(width).h(height)
    }

    /// Fills the width offered.
    fn w_full(mut self) -> Self {
        self.style_mut().width = Length::Full;
        self
    }

    /// Fills the height offered.
    fn h_full(mut self) -> Self {
        self.style_mut().height = Length::Full;
        self
    }

    /// Fills the room offered in both directions.
    fn full(self) -> Self {
        self.w_full().h_full()
    }

    /// Bounds the width below.
    fn min_w(mut self, width: f32) -> Self {
        self.style_mut().min_width = Some(width);
        self
    }

    /// Bounds the height below.
    fn min_h(mut self, height: f32) -> Self {
        self.style_mut().min_height = Some(height);
        self
    }

    /// Bounds the width above.
    fn max_w(mut self, width: f32) -> Self {
        self.style_mut().max_width = Some(width);
        self
    }

    /// Bounds the height above.
    fn max_h(mut self, height: f32) -> Self {
        self.style_mut().max_height = Some(height);
        self
    }

    /// Takes a share of the room left along the parent's axis.
    fn flex_grow(mut self, grow: f32) -> Self {
        self.style_mut().flex_grow = grow;
        self
    }

    /// Takes an equal share of the room left along the parent's axis.
    fn grow(self) -> Self {
        self.flex_grow(1.0)
    }

    /// Gives up length along the parent's axis when the siblings do not fit.
    fn shrink(mut self) -> Self {
        self.style_mut().flex_shrink = 1.0;
        self
    }

    /// Aligns children to the start of the cross axis.
    fn items_start(mut self) -> Self {
        self.style_mut().align = Align::Start;
        self
    }

    /// Centres children on the cross axis.
    fn items_center(mut self) -> Self {
        self.style_mut().align = Align::Center;
        self
    }

    /// Aligns children to the end of the cross axis.
    fn items_end(mut self) -> Self {
        self.style_mut().align = Align::End;
        self
    }

    /// Stretches children across the cross axis.
    fn items_stretch(mut self) -> Self {
        self.style_mut().align = Align::Stretch;
        self
    }

    /// Places this element on the parent's cross axis, whatever the parent's
    /// alignment.
    fn align_self(mut self, align: Align) -> Self {
        self.style_mut().align_self = Some(align);
        self
    }

    /// Packs children at the start of the stacking axis.
    fn justify_start(mut self) -> Self {
        self.style_mut().justify = Justify::Start;
        self
    }

    /// Packs children in the middle of the stacking axis.
    fn justify_center(mut self) -> Self {
        self.style_mut().justify = Justify::Center;
        self
    }

    /// Packs children at the end of the stacking axis.
    fn justify_end(mut self) -> Self {
        self.style_mut().justify = Justify::End;
        self
    }

    /// Divides the leftover room between the children.
    fn justify_between(mut self) -> Self {
        self.style_mut().justify = Justify::Between;
        self
    }

    /// Fills the background.
    fn bg(mut self, fill: impl Into<Fill>) -> Self {
        self.style_mut().background = fill.into();
        self
    }

    /// Fills the background while the pointer is over the element.
    fn hover_bg(mut self, fill: impl Into<Fill>) -> Self {
        self.style_mut().hover_background = Some(fill.into());
        self
    }

    /// Fills the background while the pointer is held on the element.
    fn active_bg(mut self, fill: impl Into<Fill>) -> Self {
        self.style_mut().active_background = Some(fill.into());
        self
    }

    /// Draws a border inside the bounds.
    fn border(mut self, width: f32, color: Rgba) -> Self {
        let style = self.style_mut();
        style.border_width = width;
        style.border_color = color;
        self
    }

    /// Changes the border colour while the pointer is over the element.
    fn hover_border(mut self, color: Rgba) -> Self {
        self.style_mut().hover_border_color = Some(color);
        self
    }

    /// Changes the border colour while the element has keyboard focus.
    fn focus_border(mut self, color: Rgba) -> Self {
        self.style_mut().focus_border_color = Some(color);
        self
    }

    /// Rounds the corners.
    fn rounded(mut self, radii: impl Into<Corners>) -> Self {
        self.style_mut().radii = radii.into();
        self
    }

    /// Clips the children to the bounds.
    fn overflow_hidden(mut self) -> Self {
        self.style_mut().overflow_hidden = true;
        self
    }

    /// Applies `build` only when `condition` holds.
    fn when(self, condition: bool, build: impl FnOnce(Self) -> Self) -> Self {
        if condition { build(self) } else { self }
    }

    /// Applies `build` with the value only when there is one.
    fn when_some<T>(self, value: Option<T>, build: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(value) => build(self, value),
            None => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bare element for exercising the setters.
    struct Probe(Style);

    impl Styled for Probe {
        /// The style being built.
        fn style_mut(&mut self) -> &mut Style {
            &mut self.0
        }
    }

    /// Setters write their fields and chain.
    #[test]
    fn setters_chain() {
        let Probe(style) = Probe(Style::default())
            .row()
            .p(4.0)
            .px(8.0)
            .gap(3.0)
            .w(100.0)
            .h_full()
            .max_w(200.0)
            .items_center()
            .justify_between()
            .rounded(2.0)
            .when(true, |probe| probe.grow())
            .when(false, |probe| probe.flex_grow(9.0));
        assert_eq!(style.axis, Axis::Horizontal);
        assert_eq!(style.padding, Edges::new(8.0, 4.0, 8.0, 4.0));
        assert_eq!(style.gap, 3.0);
        assert_eq!(style.width, Length::Px(100.0));
        assert_eq!(style.height, Length::Full);
        assert_eq!(style.max_width, Some(200.0));
        assert_eq!(style.align, Align::Center);
        assert_eq!(style.justify, Justify::Between);
        assert_eq!(style.radii, Corners::all(2.0));
        assert_eq!(style.flex_grow, 1.0);
    }

    /// Lengths clamp between the minimum and the maximum.
    #[test]
    fn clamp_length_applies_both_bounds() {
        let style = Style {
            min_width: Some(10.0),
            max_width: Some(50.0),
            ..Style::default()
        };
        assert_eq!(style.clamp_length(Axis::Horizontal, 5.0), 10.0);
        assert_eq!(style.clamp_length(Axis::Horizontal, 30.0), 30.0);
        assert_eq!(style.clamp_length(Axis::Horizontal, 90.0), 50.0);
        assert_eq!(style.clamp_length(Axis::Vertical, 90.0), 90.0);
    }

    /// Full along an axis grows with at least one share.
    #[test]
    fn full_grows() {
        let style = Style {
            height: Length::Full,
            ..Style::default()
        };
        assert_eq!(style.grow_along(Axis::Vertical), 1.0);
        assert_eq!(style.grow_along(Axis::Horizontal), 0.0);
    }
}
