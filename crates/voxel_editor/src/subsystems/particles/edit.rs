//! The edit math of the curve and gradient editors: inserting, moving and
//! erasing points and stops, sampling, the canvas mapping and picking.

use voxel_document::{
    Curve, CurveInterpolation, CurvePoint, Gradient, GradientStop, ParticleColor,
};

/// The pixel distance within which a point or stop is picked.
pub const PICK_RADIUS: f32 = 7.0;

/// The value range shown on the vertical axis of a curve editor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveRange {
    /// The value at the bottom of the canvas.
    pub low: f32,
    /// The value at the top of the canvas.
    pub high: f32,
}

impl CurveRange {
    /// Builds a range from its bounds.
    pub const fn new(low: f32, high: f32) -> Self {
        Self { low, high }
    }
}

impl Default for CurveRange {
    /// The range 0 to 1.
    fn default() -> Self {
        Self {
            low: 0.0,
            high: 1.0,
        }
    }
}

/// A position in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPoint {
    /// The horizontal position.
    pub x: f32,
    /// The vertical position.
    pub y: f32,
}

impl ScreenPoint {
    /// Builds a position.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A gradient stop index and the offset it moves to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientMove {
    /// The stop to move.
    pub index: usize,
    /// The new offset, clamped to 0 to 1.
    pub offset: f32,
}

/// The screen rectangle of a curve editor and the value range it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveCanvas {
    /// The top-left corner.
    pub min: ScreenPoint,
    /// The width and height.
    pub size: ScreenPoint,
    /// The value range of the vertical axis.
    pub range: CurveRange,
}

impl CurveCanvas {
    /// The vertical span of the range, never zero.
    fn span(&self) -> f32 {
        (self.range.high - self.range.low).max(1e-6)
    }

    /// Converts a curve point to screen coordinates.
    pub fn to_screen(&self, point: CurvePoint) -> ScreenPoint {
        let span = self.span();
        ScreenPoint {
            x: self.min.x + point.offset * self.size.x,
            y: self.min.y + self.size.y - ((point.value - self.range.low) / span) * self.size.y,
        }
    }

    /// Converts screen coordinates to a curve point clamped to the canvas range.
    pub fn to_point(&self, screen: ScreenPoint) -> CurvePoint {
        let span = self.span();
        CurvePoint {
            offset: ((screen.x - self.min.x) / self.size.x.max(1.0)).clamp(0.0, 1.0),
            value: (self.range.low
                + ((self.min.y + self.size.y - screen.y) / self.size.y.max(1.0)) * span)
                .clamp(self.range.low, self.range.high),
        }
    }

    /// Finds the curve point within picking distance of the mouse, the nearest
    /// one winning and the later one on a tie.
    pub fn nearest_point(&self, curve: &Curve, mouse: ScreenPoint) -> Option<usize> {
        let mut found = None;
        let mut best = PICK_RADIUS * PICK_RADIUS;
        for (index, point) in curve.points.iter().enumerate() {
            let at = self.to_screen(*point);
            let dx = at.x - mouse.x;
            let dy = at.y - mouse.y;
            let distance = dx * dx + dy * dy;
            if distance <= best {
                best = distance;
                found = Some(index);
            }
        }
        found
    }
}

/// Finds the gradient stop within picking distance of the mouse on a bar that
/// starts at `left` and is `width` wide.
pub fn nearest_stop(gradient: &Gradient, left: f32, width: f32, mouse_x: f32) -> Option<usize> {
    let mut found = None;
    let mut best = PICK_RADIUS;
    for (index, stop) in gradient.stops.iter().enumerate() {
        let x = left + stop.offset * width;
        let distance = (x - mouse_x).abs();
        if distance <= best {
            best = distance;
            found = Some(index);
        }
    }
    found
}

/// The first index whose offset is greater than `offset` among sorted offsets.
fn upper_bound(offsets: impl Iterator<Item = f32>, offset: f32) -> usize {
    offsets.take_while(|candidate| *candidate <= offset).count()
}

/// Inserts a point, keeping the points ordered by offset; the offset is clamped
/// to 0 to 1. Returns the index of the new point.
pub fn insert_curve_point(curve: &mut Curve, mut point: CurvePoint) -> usize {
    point.offset = point.offset.clamp(0.0, 1.0);
    let index = upper_bound(curve.points.iter().map(|each| each.offset), point.offset);
    curve.points.insert(index, point);
    index
}

/// Moves a point without letting it pass its neighbours; ignored when the index
/// is out of range.
pub fn move_curve_point(curve: &mut Curve, index: usize, point: CurvePoint) {
    if index >= curve.points.len() {
        return;
    }
    let low = if index > 0 {
        curve.points[index - 1].offset
    } else {
        0.0
    };
    let high = curve.points.get(index + 1).map_or(1.0, |next| next.offset);
    curve.points[index] = CurvePoint {
        offset: point.offset.clamp(low, high),
        value: point.value,
    };
}

/// Removes a point; ignored when the index is out of range.
pub fn erase_curve_point(curve: &mut Curve, index: usize) {
    if index < curve.points.len() {
        curve.points.remove(index);
    }
}

/// Inserts a stop coloured by the gradient at that offset, clamped to 0 to 1.
/// Returns the index of the new stop.
pub fn insert_gradient_stop(gradient: &mut Gradient, offset: f32) -> usize {
    let offset = offset.clamp(0.0, 1.0);
    let stop = GradientStop {
        offset,
        value: sample_gradient(gradient, offset),
    };
    let index = upper_bound(gradient.stops.iter().map(|each| each.offset), offset);
    gradient.stops.insert(index, stop);
    index
}

/// Moves a stop, reordering the stops by offset. Returns the stop's index after
/// reordering, or the given index when it is out of range.
pub fn move_gradient_stop(gradient: &mut Gradient, change: GradientMove) -> usize {
    if change.index >= gradient.stops.len() {
        return change.index;
    }
    let mut moved = gradient.stops.remove(change.index);
    moved.offset = change.offset.clamp(0.0, 1.0);
    let placed = upper_bound(gradient.stops.iter().map(|each| each.offset), moved.offset);
    gradient.stops.insert(placed, moved);
    placed
}

/// Removes a stop; ignored when the index is out of range.
pub fn erase_gradient_stop(gradient: &mut Gradient, index: usize) {
    if index < gradient.stops.len() {
        gradient.stops.remove(index);
    }
}

/// The smoothstep of a blend factor.
fn smooth_blend(blend: f32) -> f32 {
    blend * blend * (3.0 - 2.0 * blend)
}

/// Samples a curve at an offset; an empty curve is 1.
pub fn sample_curve(curve: &Curve, offset: f32) -> f32 {
    let points = &curve.points;
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 1.0;
    };
    if offset <= first.offset {
        return first.value;
    }
    if offset >= last.offset {
        return last.value;
    }
    let mut upper = 1;
    while upper < points.len() && points[upper].offset < offset {
        upper += 1;
    }
    let from = points[upper - 1];
    let to = points[upper];
    let span = to.offset - from.offset;
    let mut blend = if span > 0.0 {
        (offset - from.offset) / span
    } else {
        1.0
    };
    if curve.interpolation == CurveInterpolation::Smooth {
        blend = smooth_blend(blend);
    }
    from.value + (to.value - from.value) * blend
}

/// Samples a gradient at an offset; an empty gradient is opaque white.
pub fn sample_gradient(gradient: &Gradient, offset: f32) -> ParticleColor {
    let stops = &gradient.stops;
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return white();
    };
    if offset <= first.offset {
        return first.value;
    }
    if offset >= last.offset {
        return last.value;
    }
    let mut upper = 1;
    while upper < stops.len() && stops[upper].offset < offset {
        upper += 1;
    }
    let from = stops[upper - 1];
    let to = stops[upper];
    let span = to.offset - from.offset;
    let blend = if span > 0.0 {
        (offset - from.offset) / span
    } else {
        1.0
    };
    let mix = |a: f32, b: f32| a + (b - a) * blend;
    ParticleColor {
        color: voxel_document::Color {
            r: mix(from.value.color.r, to.value.color.r),
            g: mix(from.value.color.g, to.value.color.g),
            b: mix(from.value.color.b, to.value.color.b),
        },
        alpha: mix(from.value.alpha, to.value.alpha),
    }
}

/// The colour of an empty gradient: the default colour at full opacity.
fn white() -> ParticleColor {
    ParticleColor {
        color: voxel_document::Color::default(),
        alpha: 1.0,
    }
}

/// A curve preset button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurvePreset {
    /// From the bottom to the top.
    Rise,
    /// From the top to the bottom.
    Fall,
    /// Up to the top at the middle and back.
    Bell,
}

impl CurvePreset {
    /// Every preset in button order.
    pub const ALL: [Self; 3] = [Self::Rise, Self::Fall, Self::Bell];

    /// The button label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Rise => "Rise",
            Self::Fall => "Fall",
            Self::Bell => "Bell",
        }
    }

    /// The points of the preset, with 0 and 1 clamped into the range.
    pub fn points(self, range: CurveRange) -> Vec<CurvePoint> {
        let top = 1.0_f32.clamp(range.low, range.high);
        let bottom = 0.0_f32.clamp(range.low, range.high);
        let point = |offset, value| CurvePoint { offset, value };
        match self {
            Self::Rise => vec![point(0.0, bottom), point(1.0, top)],
            Self::Fall => vec![point(0.0, top), point(1.0, bottom)],
            Self::Bell => vec![point(0.0, bottom), point(0.5, top), point(1.0, bottom)],
        }
    }
}

/// Replaces a curve's points with a preset.
pub fn apply_curve_preset(curve: &mut Curve, preset: CurvePreset, range: CurveRange) {
    curve.points = preset.points(range);
}

/// Removes every point of a curve.
pub fn clear_curve(curve: &mut Curve) {
    curve.points.clear();
}

/// Switches a curve between smooth and linear interpolation.
pub fn set_curve_smooth(curve: &mut Curve, smooth: bool) {
    curve.interpolation = if smooth {
        CurveInterpolation::Smooth
    } else {
        CurveInterpolation::Linear
    };
}

#[cfg(test)]
mod tests {
    use voxel_document::Color;

    use super::*;

    /// Builds a curve point.
    fn point(offset: f32, value: f32) -> CurvePoint {
        CurvePoint { offset, value }
    }

    /// Reports whether two numbers are within a small tolerance.
    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// Curve edits keep points ordered, clamped and in range.
    #[test]
    fn curve_edits() {
        let mut curve = Curve::default();
        assert_eq!(insert_curve_point(&mut curve, point(0.5, 1.0)), 0);
        assert_eq!(insert_curve_point(&mut curve, point(0.0, 0.0)), 0);
        assert_eq!(insert_curve_point(&mut curve, point(2.0, 0.5)), 2);
        assert!(approx(curve.points[2].offset, 1.0));
        move_curve_point(&mut curve, 1, point(1.5, 3.0));
        assert!(approx(curve.points[1].offset, 1.0));
        assert!(approx(curve.points[1].value, 3.0));
        move_curve_point(&mut curve, 1, point(-1.0, 2.0));
        assert!(approx(curve.points[1].offset, 0.0));
        erase_curve_point(&mut curve, 0);
        erase_curve_point(&mut curve, 9);
        assert_eq!(curve.points.len(), 2);
    }

    /// Gradient edits sample the colour of an inserted stop and reorder moves.
    #[test]
    fn gradient_edits() {
        let mut gradient = Gradient::default();
        assert_eq!(insert_gradient_stop(&mut gradient, 0.0), 0);
        gradient.stops[0].value = ParticleColor {
            color: Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            alpha: 1.0,
        };
        assert_eq!(insert_gradient_stop(&mut gradient, 1.0), 1);
        gradient.stops[1].value = ParticleColor {
            color: Color {
                r: 0.0,
                g: 0.0,
                b: 1.0,
            },
            alpha: 0.0,
        };
        let middle = insert_gradient_stop(&mut gradient, 0.5);
        assert_eq!(middle, 1);
        assert!(approx(gradient.stops[middle].value.color.r, 0.5));
        assert!(approx(gradient.stops[middle].value.alpha, 0.5));
        let placed = move_gradient_stop(
            &mut gradient,
            GradientMove {
                index: 0,
                offset: 0.75,
            },
        );
        assert_eq!(placed, 1);
        assert!(approx(gradient.stops[0].offset, 0.5));
        erase_gradient_stop(&mut gradient, 0);
        assert_eq!(gradient.stops.len(), 2);
    }

    /// Moving an out of range stop reports the given index and changes nothing.
    #[test]
    fn moving_a_missing_stop_is_ignored() {
        let mut gradient = Gradient::default();
        let change = GradientMove {
            index: 3,
            offset: 0.2,
        };
        assert_eq!(move_gradient_stop(&mut gradient, change), 3);
        assert!(gradient.stops.is_empty());
    }

    /// Sampling interpolates linearly or smoothly and defaults to one.
    #[test]
    fn curve_sampling() {
        let mut curve = Curve::default();
        assert!(approx(sample_curve(&curve, 0.3), 1.0));
        curve.points = vec![point(0.0, 0.0), point(1.0, 2.0)];
        assert!(approx(sample_curve(&curve, 0.25), 0.5));
        set_curve_smooth(&mut curve, true);
        assert!(approx(sample_curve(&curve, 0.25), 2.0 * 0.15625));
        assert!(approx(sample_curve(&curve, 2.0), 2.0));
    }

    /// The canvas maps points to the screen and back, flipping the vertical axis.
    #[test]
    fn canvas_mapping_round_trips() {
        let canvas = CurveCanvas {
            min: ScreenPoint::new(10.0, 20.0),
            size: ScreenPoint::new(100.0, 80.0),
            range: CurveRange::new(-1.0, 1.0),
        };
        let at = canvas.to_screen(point(0.5, 0.0));
        assert!(approx(at.x, 60.0) && approx(at.y, 60.0));
        let back = canvas.to_point(at);
        assert!(approx(back.offset, 0.5) && approx(back.value, 0.0));
        let clamped = canvas.to_point(ScreenPoint::new(-50.0, 500.0));
        assert!(approx(clamped.offset, 0.0) && approx(clamped.value, -1.0));
    }

    /// Picking chooses the nearest point inside the radius.
    #[test]
    fn picking() {
        let canvas = CurveCanvas {
            min: ScreenPoint::new(0.0, 0.0),
            size: ScreenPoint::new(100.0, 100.0),
            range: CurveRange::default(),
        };
        let curve = Curve {
            points: vec![point(0.0, 0.0), point(0.5, 0.5)],
            ..Curve::default()
        };
        assert_eq!(
            canvas.nearest_point(&curve, ScreenPoint::new(52.0, 50.0)),
            Some(1)
        );
        assert_eq!(
            canvas.nearest_point(&curve, ScreenPoint::new(30.0, 30.0)),
            None
        );
        let mut gradient = Gradient::default();
        insert_gradient_stop(&mut gradient, 0.5);
        assert_eq!(nearest_stop(&gradient, 0.0, 100.0, 54.0), Some(0));
        assert_eq!(nearest_stop(&gradient, 0.0, 100.0, 70.0), None);
    }

    /// Presets clamp their ends into the range and replace the points.
    #[test]
    fn presets() {
        let mut curve = Curve::default();
        let range = CurveRange::new(-1.0, 0.5);
        apply_curve_preset(&mut curve, CurvePreset::Bell, range);
        assert_eq!(curve.points.len(), 3);
        assert!(approx(curve.points[1].value, 0.5));
        assert!(approx(curve.points[0].value, 0.0));
        apply_curve_preset(&mut curve, CurvePreset::Fall, range);
        assert_eq!(curve.points.len(), 2);
        clear_curve(&mut curve);
        assert!(curve.points.is_empty());
    }
}
