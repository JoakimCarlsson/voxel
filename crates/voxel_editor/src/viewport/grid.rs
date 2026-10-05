//! The ground grid and the world axes, as lines the renderer draws into the
//! world so that surfaces hide them.

use voxel_gui::{Rgba, Theme};
use voxel_math::Vec3;
use voxel_render::frame::Color;
use voxel_render::{DebugLines, DebugStyle};

/// The half extent of the grid in meters.
pub const GRID_EXTENT: f32 = 20.0;
/// The distance between grid lines in meters.
pub const GRID_SPACING: f32 = 0.5;
/// Every this many lines is a major line.
const MAJOR_STEP: i32 = 10;
/// The opacity of minor lines.
const MINOR_ALPHA: f32 = 90.0 / 255.0;
/// The opacity of major lines.
const MAJOR_ALPHA: f32 = 170.0 / 255.0;
/// The opacity of the axis lines.
const AXIS_ALPHA: f32 = 160.0 / 255.0;
/// The width of a grid line in pixels.
const LINE_WIDTH: f32 = 1.0;

/// The style of a line of a colour and opacity.
fn style(color: Rgba, alpha: f32) -> DebugStyle {
    DebugStyle::new(Color::new(color.r, color.g, color.b))
        .width(LINE_WIDTH)
        .alpha(alpha)
}

/// The grid on the ground plane with the x and z axes drawn over it.
pub fn grid_lines(theme: &Theme) -> DebugLines {
    let palette = &theme.palette;
    let mut lines = DebugLines::new();
    let count = (GRID_EXTENT / GRID_SPACING).round() as i32;
    for index in -count..=count {
        let offset = index as f32 * GRID_SPACING;
        let major = index % MAJOR_STEP == 0;
        let look = style(
            palette.border,
            if major { MAJOR_ALPHA } else { MINOR_ALPHA },
        );
        lines.line(
            Vec3::new(offset, 0.0, -GRID_EXTENT),
            Vec3::new(offset, 0.0, GRID_EXTENT),
            look,
        );
        lines.line(
            Vec3::new(-GRID_EXTENT, 0.0, offset),
            Vec3::new(GRID_EXTENT, 0.0, offset),
            look,
        );
    }
    lines.line(
        Vec3::new(-GRID_EXTENT, 0.0, 0.0),
        Vec3::new(GRID_EXTENT, 0.0, 0.0),
        style(palette.axis_x, AXIS_ALPHA),
    );
    lines.line(
        Vec3::new(0.0, 0.0, -GRID_EXTENT),
        Vec3::new(0.0, 0.0, GRID_EXTENT),
        style(palette.axis_z, AXIS_ALPHA),
    );
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grid has a line each way per step, plus the two axes.
    #[test]
    fn grid_line_count() {
        let lines = grid_lines(&Theme::default());
        let per_direction = (GRID_EXTENT / GRID_SPACING) as usize * 2 + 1;
        assert_eq!(lines.len(), per_direction * 2 + 2);
    }
}
