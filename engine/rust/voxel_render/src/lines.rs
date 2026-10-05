//! Debug lines: segments in world space the renderer draws over the finished
//! image, the way a game shows a collision shape, a path or a ray.
//!
//! A [`DebugLines`] is filled by the caller each frame and handed to
//! [`crate::WorldRenderer::render_to`] through [`crate::Output::with_debug`].
//! Lines are drawn after the tone map, as quads a fixed number of pixels wide
//! with soft edges, so they stay crisp whatever the renderer's resolution.
//! A line is either depth tested against what the frame drew, and hidden
//! behind surfaces, or drawn as an overlay that shows through them.

use voxel_math::{Basis, Transform, Vec3};

use crate::frame::Color;

/// Segments per circle.
const CIRCLE_SEGMENTS: u32 = 32;

/// Width in pixels of a line that does not ask for one.
pub const DEFAULT_WIDTH: f32 = 1.5;

/// The head of an arrow is this share of its length.
const ARROW_HEAD_SHARE: f32 = 0.2;

/// Whether a line is hidden behind the surfaces the frame drew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    /// Hidden where a surface lies between the line and the camera.
    #[default]
    Tested,
    /// Drawn over everything.
    Overlay,
}

/// How a line looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugStyle {
    /// The colour as it is shown, in the target's colour space.
    pub color: Color,
    /// Opacity from zero to one.
    pub alpha: f32,
    /// Width in pixels.
    pub width: f32,
    /// Whether the line is hidden behind surfaces.
    pub depth: Depth,
}

impl DebugStyle {
    /// An opaque, depth tested line of the default width in `color`.
    pub const fn new(color: Color) -> Self {
        Self {
            color,
            alpha: 1.0,
            width: DEFAULT_WIDTH,
            depth: Depth::Tested,
        }
    }

    /// The style with a width of `width` pixels.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The style with an opacity of `alpha`.
    #[must_use]
    pub const fn alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    /// The style drawn over every surface.
    #[must_use]
    pub const fn overlay(mut self) -> Self {
        self.depth = Depth::Overlay;
        self
    }
}

/// A segment as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Segment {
    /// The start in world space.
    pub start: [f32; 3],
    /// Width in pixels.
    pub width: f32,
    /// The end in world space.
    pub end: [f32; 3],
    /// One when the segment is depth tested.
    pub flags: u32,
    /// Colour and opacity.
    pub color: [f32; 4],
}

/// The segments of one frame.
#[derive(Clone, Debug, Default)]
pub struct DebugLines {
    /// The segments, in the order they were added.
    segments: Vec<Segment>,
}

impl DebugLines {
    /// Creates an empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes every segment, keeping the allocation.
    pub fn clear(&mut self) {
        self.segments.clear();
    }

    /// Whether there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The number of segments.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// The segments, for the renderer to upload.
    pub(crate) fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Adds the segment from `start` to `end`.
    pub fn line(&mut self, start: Vec3, end: Vec3, style: DebugStyle) {
        self.segments.push(Segment {
            start: start.to_array(),
            width: style.width,
            end: end.to_array(),
            flags: u32::from(style.depth == Depth::Tested),
            color: [style.color.r, style.color.g, style.color.b, style.alpha],
        });
    }

    /// Adds the segments through `points`, joining the last to the first when `closed`.
    pub fn polyline(&mut self, points: &[Vec3], closed: bool, style: DebugStyle) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], style);
        }
        if let (true, Some(&first), Some(&last)) = (closed, points.first(), points.last())
            && points.len() > 2
        {
            self.line(last, first, style);
        }
    }

    /// Adds the twelve edges of the axis aligned box from `low` to `high`.
    pub fn aabb(&mut self, low: Vec3, high: Vec3, style: DebugStyle) {
        self.oriented_box(
            &Transform::new(Basis::IDENTITY, (low + high) * 0.5),
            (high - low) * 0.5,
            style,
        );
    }

    /// Adds the twelve edges of the box centred on `transform`'s origin, with
    /// half its size along each of the transform's axes in `half_extents`.
    pub fn oriented_box(&mut self, transform: &Transform, half_extents: Vec3, style: DebugStyle) {
        let corner = |index: u32| {
            let sign = |bit: u32| if index & bit != 0 { 1.0 } else { -1.0 };
            transform.transform_point(Vec3::new(
                sign(1) * half_extents.x,
                sign(2) * half_extents.y,
                sign(4) * half_extents.z,
            ))
        };
        for index in 0..8u32 {
            for bit in [1u32, 2, 4] {
                if index & bit == 0 {
                    self.line(corner(index), corner(index | bit), style);
                }
            }
        }
    }

    /// Adds a circle around `center`, in the plane of the vectors `x` and `y`,
    /// whose lengths are its radii.
    pub fn circle(&mut self, center: Vec3, x: Vec3, y: Vec3, style: DebugStyle) {
        let point = |step: u32| {
            let angle = step as f32 / CIRCLE_SEGMENTS as f32 * std::f32::consts::TAU;
            center + x * angle.cos() + y * angle.sin()
        };
        for step in 0..CIRCLE_SEGMENTS {
            self.line(point(step), point(step + 1), style);
        }
    }

    /// Adds a sphere as three circles about the axes.
    pub fn sphere(&mut self, center: Vec3, radius: f32, style: DebugStyle) {
        let x = Vec3::new(radius, 0.0, 0.0);
        let y = Vec3::new(0.0, radius, 0.0);
        let z = Vec3::new(0.0, 0.0, radius);
        self.circle(center, x, y, style);
        self.circle(center, y, z, style);
        self.circle(center, z, x, style);
    }

    /// Adds an arrow from `start` to `end`, its head at `end`.
    pub fn arrow(&mut self, start: Vec3, end: Vec3, style: DebugStyle) {
        self.line(start, end, style);
        let along = end - start;
        let length = along.length();
        if length <= f32::EPSILON {
            return;
        }
        let direction = along / length;
        let side = orthonormal_to(direction);
        let up = direction.cross(side);
        let head = length * ARROW_HEAD_SHARE;
        let base = end - direction * head;
        for wing in [side, -side, up, -up] {
            self.line(end, base + wing * (head * 0.5), style);
        }
    }

    /// Adds the three axes of `transform` from its origin, each `length` long:
    /// x in red, y in green and z in blue.
    pub fn axes(&mut self, transform: &Transform, length: f32, style: DebugStyle) {
        let origin = transform.origin;
        let axes = [
            (transform.basis.x, Color::new(1.0, 0.2, 0.2)),
            (transform.basis.y, Color::new(0.2, 1.0, 0.2)),
            (transform.basis.z, Color::new(0.3, 0.4, 1.0)),
        ];
        for (axis, color) in axes {
            let size = axis.length();
            let unit = if size > 0.0 { axis / size } else { Vec3::ZERO };
            self.line(
                origin,
                origin + unit * length,
                DebugStyle { color, ..style },
            );
        }
    }
}

/// A unit vector perpendicular to the unit vector `direction`.
fn orthonormal_to(direction: Vec3) -> Vec3 {
    let sign = 1.0_f32.copysign(direction.z);
    let a = -1.0 / (sign + direction.z);
    let b = direction.x * direction.y * a;
    Vec3::new(b, sign + direction.y * direction.y * a, -direction.y)
}
