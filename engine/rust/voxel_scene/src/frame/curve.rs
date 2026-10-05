//! Sampling of the curves and gradients an effect authors, in the order the
//! C++ particle effect samples them.

use voxel_render::frame::Color;

/// A point of a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    /// Position along the curve.
    pub offset: f32,
    /// Value at the offset.
    pub value: f32,
}

/// A curve over `[0, 1]`, its points sorted by offset.
#[derive(Clone, Copy, Debug)]
pub struct Curve<'a> {
    /// Whether the blend between points is smoothed.
    pub smooth: bool,
    /// The points.
    pub points: &'a [CurvePoint],
}

/// A stop of a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// Position along the gradient.
    pub offset: f32,
    /// Colour at the offset.
    pub color: Color,
    /// Opacity at the offset.
    pub alpha: f32,
}

/// A colour with an opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    /// The colour.
    pub color: Color,
    /// The opacity.
    pub alpha: f32,
}

impl Default for Rgba {
    /// Returns opaque white.
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            alpha: 1.0,
        }
    }
}

/// A gradient over `[0, 1]`, its stops sorted by offset.
#[derive(Clone, Copy, Debug)]
pub struct Gradient<'a> {
    /// The stops.
    pub stops: &'a [GradientStop],
}

/// Smooths a blend factor.
fn smooth_blend(blend: f32) -> f32 {
    blend * blend * (3.0 - (2.0 * blend))
}

/// Finds the first index past the first whose offset is not below `offset`,
/// where `offset_of` reads an element's offset.
fn upper_index(count: usize, offset: f32, offset_of: impl Fn(usize) -> f32) -> usize {
    let mut upper = 1;
    while upper < count && offset_of(upper) < offset {
        upper += 1;
    }
    upper
}

impl Curve<'_> {
    /// Whether the curve has no points.
    pub const fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Samples the curve; one when it has no points, the end values outside
    /// its range.
    pub fn sample(&self, offset: f32) -> f32 {
        let points = self.points;
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return 1.0;
        };
        if offset <= first.offset {
            return first.value;
        }
        if offset >= last.offset {
            return last.value;
        }
        let upper = upper_index(points.len(), offset, |index| points[index].offset);
        let from = points[upper - 1];
        let to = points[upper];
        let span = to.offset - from.offset;
        let mut blend = if span > 0.0 {
            (offset - from.offset) / span
        } else {
            1.0
        };
        if self.smooth {
            blend = smooth_blend(blend);
        }
        from.value + ((to.value - from.value) * blend)
    }
}

impl Gradient<'_> {
    /// Whether the gradient has no stops.
    pub const fn is_empty(&self) -> bool {
        self.stops.is_empty()
    }

    /// Samples the gradient; opaque white when it has no stops, the end stops
    /// outside its range.
    pub fn sample(&self, offset: f32) -> Rgba {
        let stops = self.stops;
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
            return Rgba::default();
        };
        if offset <= first.offset {
            return Rgba {
                color: first.color,
                alpha: first.alpha,
            };
        }
        if offset >= last.offset {
            return Rgba {
                color: last.color,
                alpha: last.alpha,
            };
        }
        let upper = upper_index(stops.len(), offset, |index| stops[index].offset);
        let from = stops[upper - 1];
        let to = stops[upper];
        let span = to.offset - from.offset;
        let blend = if span > 0.0 {
            (offset - from.offset) / span
        } else {
            1.0
        };
        let mix = |a: f32, b: f32| a + ((b - a) * blend);
        Rgba {
            color: Color::new(
                mix(from.color.r, to.color.r),
                mix(from.color.g, to.color.g),
                mix(from.color.b, to.color.b),
            ),
            alpha: mix(from.alpha, to.alpha),
        }
    }
}
