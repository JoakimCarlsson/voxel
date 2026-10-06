//! Points, sizes, rectangles, edges and axes in logical pixels.
//!
//! Everything a tree lays out and paints is in logical pixels; the draw list
//! multiplies by the display scale factor when it writes vertices.

use std::ops::{Add, Sub};

/// A position in logical pixels from the top left of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Distance from the left edge.
    pub x: f32,
    /// Distance from the top edge.
    pub y: f32,
}

impl Point {
    /// The origin.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// A point at `x`, `y`.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// The point moved by `dx` and `dy`.
    pub const fn offset(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }

    /// The coordinate along an axis.
    pub fn along(self, axis: Axis) -> f32 {
        match axis {
            Axis::Horizontal => self.x,
            Axis::Vertical => self.y,
        }
    }

    /// The distance to another point.
    pub fn distance(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}

impl Add for Point {
    type Output = Self;

    /// Adds component by component.
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point {
    type Output = Self;

    /// Subtracts component by component.
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

/// A width and a height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// The horizontal extent.
    pub width: f32,
    /// The vertical extent.
    pub height: f32,
}

impl Size {
    /// No extent.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// An extent no layout limits, for measuring content against all the room
    /// it wants.
    pub const UNBOUNDED: Self = Self::new(f32::INFINITY, f32::INFINITY);

    /// A size of `width` by `height`.
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// The extent along an axis.
    pub fn along(self, axis: Axis) -> f32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    /// The extent across an axis.
    pub fn across(self, axis: Axis) -> f32 {
        self.along(axis.cross())
    }

    /// A size from an extent along an axis and one across it.
    pub fn from_axis(axis: Axis, along: f32, across: f32) -> Self {
        match axis {
            Axis::Horizontal => Self::new(along, across),
            Axis::Vertical => Self::new(across, along),
        }
    }

    /// The size with the extent along an axis replaced.
    pub fn with_along(self, axis: Axis, along: f32) -> Self {
        Self::from_axis(axis, along, self.across(axis))
    }

    /// The size with the extent across an axis replaced.
    pub fn with_across(self, axis: Axis, across: f32) -> Self {
        Self::from_axis(axis, self.along(axis), across)
    }

    /// The larger of each extent.
    pub fn max(self, other: Self) -> Self {
        Self::new(self.width.max(other.width), self.height.max(other.height))
    }

    /// The smaller of each extent.
    pub fn min(self, other: Self) -> Self {
        Self::new(self.width.min(other.width), self.height.min(other.height))
    }
}

impl Add for Size {
    type Output = Self;

    /// Adds width to width and height to height.
    fn add(self, other: Self) -> Self {
        Self::new(self.width + other.width, self.height + other.height)
    }
}

/// The direction a container stacks its children in.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Axis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    #[default]
    Vertical,
}

impl Axis {
    /// The other axis.
    pub const fn cross(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// An axis-aligned rectangle by its top left corner and size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The top left corner.
    pub origin: Point,
    /// The extent from the origin.
    pub size: Size,
}

impl Rect {
    /// A rectangle that contains nothing.
    pub const ZERO: Self = Self::new(Point::ZERO, Size::ZERO);

    /// A rectangle from a corner and a size.
    pub const fn new(origin: Point, size: Size) -> Self {
        Self { origin, size }
    }

    /// A rectangle from loose coordinates.
    pub const fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::new(Point::new(x, y), Size::new(width, height))
    }

    /// A rectangle between two corners, empty when `max` is not past `min`.
    pub fn from_min_max(min: Point, max: Point) -> Self {
        Self::from_xywh(
            min.x,
            min.y,
            (max.x - min.x).max(0.0),
            (max.y - min.y).max(0.0),
        )
    }

    /// The x of the left edge.
    pub const fn left(&self) -> f32 {
        self.origin.x
    }

    /// The y of the top edge.
    pub const fn top(&self) -> f32 {
        self.origin.y
    }

    /// The x just past the right edge.
    pub fn right(&self) -> f32 {
        self.origin.x + self.size.width
    }

    /// The y just past the bottom edge.
    pub fn bottom(&self) -> f32 {
        self.origin.y + self.size.height
    }

    /// The width.
    pub const fn width(&self) -> f32 {
        self.size.width
    }

    /// The height.
    pub const fn height(&self) -> f32 {
        self.size.height
    }

    /// The centre point.
    pub fn center(&self) -> Point {
        Point::new(
            self.origin.x + self.size.width * 0.5,
            self.origin.y + self.size.height * 0.5,
        )
    }

    /// The bottom right corner.
    pub fn max(&self) -> Point {
        Point::new(self.right(), self.bottom())
    }

    /// Whether the rectangle has no area.
    pub fn is_empty(&self) -> bool {
        self.size.width <= 0.0 || self.size.height <= 0.0
    }

    /// Whether a point is inside; the right and bottom edges are outside.
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.left()
            && point.x < self.right()
            && point.y >= self.top()
            && point.y < self.bottom()
    }

    /// The rectangle moved by `dx` and `dy`.
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self::new(self.origin.offset(dx, dy), self.size)
    }

    /// The rectangle shrunk by `amount` on every side, never below nothing.
    pub fn inset(self, amount: f32) -> Self {
        self.inset_by(Edges::all(amount))
    }

    /// The rectangle shrunk by per-side distances, never below nothing.
    pub fn inset_by(self, edges: Edges) -> Self {
        Self::from_xywh(
            self.left() + edges.left,
            self.top() + edges.top,
            (self.size.width - edges.horizontal()).max(0.0),
            (self.size.height - edges.vertical()).max(0.0),
        )
    }

    /// The rectangle grown by `amount` on every side.
    pub fn outset(self, amount: f32) -> Self {
        Self::from_xywh(
            self.left() - amount,
            self.top() - amount,
            self.size.width + amount * 2.0,
            self.size.height + amount * 2.0,
        )
    }

    /// Whether two rectangles share any area.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.left() < other.right()
            && other.left() < self.right()
            && self.top() < other.bottom()
            && other.top() < self.bottom()
    }

    /// The area both rectangles cover, empty when they do not overlap.
    pub fn intersect(self, other: Self) -> Self {
        let left = self.left().max(other.left());
        let top = self.top().max(other.top());
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Self::from_xywh(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
    }

    /// The smallest rectangle covering both.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::from_min_max(
            Point::new(self.left().min(other.left()), self.top().min(other.top())),
            Point::new(
                self.right().max(other.right()),
                self.bottom().max(other.bottom()),
            ),
        )
    }

    /// The part of the rectangle from the start of an axis up to `length`.
    pub fn leading(self, axis: Axis, length: f32) -> Self {
        match axis {
            Axis::Horizontal => Self::from_xywh(self.left(), self.top(), length, self.height()),
            Axis::Vertical => Self::from_xywh(self.left(), self.top(), self.width(), length),
        }
    }

    /// The rectangle with the same origin and a new size.
    pub fn with_size(self, size: Size) -> Self {
        Self::new(self.origin, size)
    }
}

/// Distances to each side, for padding and insets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    /// The left distance.
    pub left: f32,
    /// The top distance.
    pub top: f32,
    /// The right distance.
    pub right: f32,
    /// The bottom distance.
    pub bottom: f32,
}

impl Edges {
    /// No distance on any side.
    pub const ZERO: Self = Self::all(0.0);

    /// The same distance on every side.
    pub const fn all(amount: f32) -> Self {
        Self::new(amount, amount, amount, amount)
    }

    /// Distances given left, top, right, bottom.
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// One distance horizontally and one vertically.
    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self::new(horizontal, vertical, horizontal, vertical)
    }

    /// The left and right distances summed.
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    /// The top and bottom distances summed.
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }

    /// The summed distances along an axis.
    pub fn along(&self, axis: Axis) -> f32 {
        match axis {
            Axis::Horizontal => self.horizontal(),
            Axis::Vertical => self.vertical(),
        }
    }

    /// The summed distances as a size.
    pub fn size(&self) -> Size {
        Size::new(self.horizontal(), self.vertical())
    }
}

/// Corner radii, clockwise from the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// The top left radius.
    pub top_left: f32,
    /// The top right radius.
    pub top_right: f32,
    /// The bottom right radius.
    pub bottom_right: f32,
    /// The bottom left radius.
    pub bottom_left: f32,
}

impl Corners {
    /// Square corners.
    pub const ZERO: Self = Self::all(0.0);

    /// The same radius on every corner.
    pub const fn all(radius: f32) -> Self {
        Self::new(radius, radius, radius, radius)
    }

    /// Radii given top left, top right, bottom right, bottom left.
    pub const fn new(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// Only the top corners rounded.
    pub const fn top(radius: f32) -> Self {
        Self::new(radius, radius, 0.0, 0.0)
    }

    /// Only the bottom corners rounded.
    pub const fn bottom(radius: f32) -> Self {
        Self::new(0.0, 0.0, radius, radius)
    }

    /// The radii as an array in clockwise order.
    pub const fn to_array(self) -> [f32; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
    }

    /// Whether every corner is square.
    pub fn is_square(&self) -> bool {
        self.to_array().iter().all(|radius| *radius <= 0.0)
    }
}

impl From<f32> for Corners {
    /// The same radius on every corner.
    fn from(radius: f32) -> Self {
        Self::all(radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Intersections of disjoint rectangles are empty and never negative.
    #[test]
    fn intersect_disjoint_is_empty() {
        let a = Rect::from_xywh(0.0, 0.0, 10.0, 10.0);
        let b = Rect::from_xywh(20.0, 20.0, 5.0, 5.0);
        let both = a.intersect(b);
        assert!(both.is_empty());
        assert!(both.width() >= 0.0 && both.height() >= 0.0);
    }

    /// The right and bottom edges are outside a rectangle.
    #[test]
    fn contains_is_half_open() {
        let rect = Rect::from_xywh(1.0, 1.0, 2.0, 2.0);
        assert!(rect.contains(Point::new(1.0, 1.0)));
        assert!(!rect.contains(Point::new(3.0, 2.0)));
        assert!(!rect.contains(Point::new(2.0, 3.0)));
    }

    /// Union ignores empty rectangles and covers both others.
    #[test]
    fn union_covers_both() {
        let a = Rect::from_xywh(0.0, 0.0, 2.0, 2.0);
        let b = Rect::from_xywh(5.0, 5.0, 1.0, 1.0);
        assert_eq!(a.union(b), Rect::from_xywh(0.0, 0.0, 6.0, 6.0));
        assert_eq!(a.union(Rect::ZERO), a);
    }

    /// Axis helpers swap the extents consistently.
    #[test]
    fn size_axis_helpers() {
        let size = Size::new(3.0, 7.0);
        assert_eq!(size.along(Axis::Horizontal), 3.0);
        assert_eq!(size.across(Axis::Horizontal), 7.0);
        assert_eq!(Size::from_axis(Axis::Vertical, 7.0, 3.0), size);
        assert_eq!(size.with_along(Axis::Vertical, 1.0), Size::new(3.0, 1.0));
    }
}
