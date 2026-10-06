//! Points, rectangles, colours and margins in pixels, with the arithmetic and
//! the operand order of `Vec2`, `Rect2` and `Color4`.

use std::ops::{Add, Mul, Sub};

use voxel_math::{select_max, select_min};

/// A point or an extent in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    /// The horizontal component.
    pub x: f32,
    /// The vertical component.
    pub y: f32,
}

impl Vec2 {
    /// A vector of two components.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// The larger of each component, like `std::max` applied to both.
    pub fn max(self, other: Self) -> Self {
        Self::new(select_max(self.x, other.x), select_max(self.y, other.y))
    }

    /// The smaller of each component, like `std::min` applied to both.
    pub fn min(self, other: Self) -> Self {
        Self::new(select_min(self.x, other.x), select_min(self.y, other.y))
    }
}

impl Add for Vec2 {
    type Output = Self;

    /// Adds component by component.
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    /// Subtracts component by component.
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;

    /// Scales both components.
    fn mul(self, scale: f32) -> Self {
        Self::new(self.x * scale, self.y * scale)
    }
}

/// An axis-aligned rectangle by its top-left corner and size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The top-left corner.
    pub position: Vec2,
    /// The width and height.
    pub size: Vec2,
}

impl Rect {
    /// A rectangle from a corner and a size.
    pub const fn new(position: Vec2, size: Vec2) -> Self {
        Self { position, size }
    }

    /// The minimum x edge.
    pub fn left(&self) -> f32 {
        self.position.x
    }

    /// The minimum y edge.
    pub fn top(&self) -> f32 {
        self.position.y
    }

    /// The maximum x edge.
    pub fn right(&self) -> f32 {
        self.position.x + self.size.x
    }

    /// The maximum y edge.
    pub fn bottom(&self) -> f32 {
        self.position.y + self.size.y
    }

    /// The corner opposite the position.
    pub fn end(&self) -> Vec2 {
        self.position + self.size
    }

    /// The centre point.
    pub fn center(&self) -> Vec2 {
        self.position + self.size * 0.5
    }

    /// Whether a point lies inside; the maximum edges are exclusive.
    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.position.x
            && point.y >= self.position.y
            && point.x < self.position.x + self.size.x
            && point.y < self.position.y + self.size.y
    }

    /// The overlap of two rectangles, with zero size where they do not overlap.
    pub fn intersection(&self, other: &Self) -> Self {
        let lower = self.position.max(other.position);
        let upper = self.end().min(other.end());
        Self::new(lower, (upper - lower).max(Vec2::default()))
    }

    /// The rectangle expanded by `amount` on every side.
    pub fn grow(&self, amount: f32) -> Self {
        Self::new(
            self.position - Vec2::new(amount, amount),
            self.size + Vec2::new(amount * 2.0, amount * 2.0),
        )
    }
}

/// An RGBA colour with float components; white by default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Alpha.
    pub a: f32,
}

impl Default for Color {
    /// Opaque white.
    fn default() -> Self {
        Self::new(1.0, 1.0, 1.0, 1.0)
    }
}

impl Color {
    /// A colour from its four components.
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// The colour with its alpha replaced.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self::new(self.r, self.g, self.b, alpha)
    }

    /// The component-wise product of two colours.
    pub fn modulated(self, by: Self) -> Self {
        Self::new(self.r * by.r, self.g * by.g, self.b * by.b, self.a * by.a)
    }
}

/// Per-side distances.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margins {
    /// The left distance.
    pub left: f32,
    /// The top distance.
    pub top: f32,
    /// The right distance.
    pub right: f32,
    /// The bottom distance.
    pub bottom: f32,
}

impl Margins {
    /// Margins of four sides.
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The summed horizontal and vertical margins.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.left + self.right, self.top + self.bottom)
    }
}
