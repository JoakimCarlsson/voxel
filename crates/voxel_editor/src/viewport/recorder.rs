//! Gizmo drawing recorded as commands and painted later: the viewport works out
//! its overlay before the interface is built, and the interface paints what was
//! recorded.

use voxel_gui::{PaintContext, Point, Rect, Rgba, Size, Theme};

use super::gizmo_draw::{Color, GizmoSink};

/// One recorded drawing command, in screen pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum OverlayCommand {
    /// A line segment.
    Line {
        /// The start.
        from: [f32; 2],
        /// The end.
        to: [f32; 2],
        /// The colour.
        color: Color,
        /// The thickness in pixels.
        thickness: f32,
    },
    /// Connected line segments.
    Polyline {
        /// The points.
        points: Vec<[f32; 2]>,
        /// The colour.
        color: Color,
        /// The thickness in pixels.
        thickness: f32,
    },
    /// A filled triangle.
    Triangle {
        /// The corners.
        corners: [[f32; 2]; 3],
        /// The colour.
        color: Color,
    },
    /// A ring.
    Ring {
        /// The centre.
        center: [f32; 2],
        /// The radius.
        radius: f32,
        /// The colour.
        color: Color,
        /// The thickness in pixels.
        thickness: f32,
    },
    /// A filled disc.
    Disc {
        /// The centre.
        center: [f32; 2],
        /// The radius.
        radius: f32,
        /// The colour.
        color: Color,
    },
    /// An axis-aligned rectangle, filled when the thickness is zero and
    /// outlined otherwise.
    Rect {
        /// The top left corner.
        min: [f32; 2],
        /// The bottom right corner.
        max: [f32; 2],
        /// The colour.
        color: Color,
        /// The outline thickness in pixels, zero for a filled rectangle.
        thickness: f32,
    },
    /// Text with its top left corner at a position.
    Label {
        /// The position.
        position: [f32; 2],
        /// The colour.
        color: Color,
        /// The words.
        text: String,
    },
}

/// A [`GizmoSink`] that keeps what it is given.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    /// The commands in drawing order.
    commands: Vec<OverlayCommand>,
}

impl Recorder {
    /// The recorded commands.
    pub fn into_commands(self) -> Vec<OverlayCommand> {
        self.commands
    }

    /// How many commands were recorded.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Whether nothing was recorded.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

impl Recorder {
    /// Records a filled rectangle.
    pub fn rect_filled(&mut self, min: [f32; 2], max: [f32; 2], color: Color) {
        self.commands.push(OverlayCommand::Rect {
            min,
            max,
            color,
            thickness: 0.0,
        });
    }

    /// Records the outline of a rectangle.
    pub fn rect_outline(&mut self, min: [f32; 2], max: [f32; 2], color: Color, thickness: f32) {
        self.commands.push(OverlayCommand::Rect {
            min,
            max,
            color,
            thickness: thickness.max(f32::EPSILON),
        });
    }
}

impl GizmoSink for Recorder {
    /// Records a line.
    fn line(&mut self, from: [f32; 2], to: [f32; 2], color: Color, thickness: f32) {
        self.commands.push(OverlayCommand::Line {
            from,
            to,
            color,
            thickness,
        });
    }

    /// Records a polyline.
    fn polyline(&mut self, points: &[[f32; 2]], color: Color, thickness: f32) {
        self.commands.push(OverlayCommand::Polyline {
            points: points.to_vec(),
            color,
            thickness,
        });
    }

    /// Records a filled triangle.
    fn triangle_filled(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], color: Color) {
        self.commands.push(OverlayCommand::Triangle {
            corners: [a, b, c],
            color,
        });
    }

    /// Records a ring.
    fn circle(&mut self, center: [f32; 2], radius: f32, color: Color, thickness: f32) {
        self.commands.push(OverlayCommand::Ring {
            center,
            radius,
            color,
            thickness,
        });
    }

    /// Records a disc.
    fn circle_filled(&mut self, center: [f32; 2], radius: f32, color: Color) {
        self.commands.push(OverlayCommand::Disc {
            center,
            radius,
            color,
        });
    }

    /// Records a label.
    fn text(&mut self, position: [f32; 2], color: Color, text: &str) {
        self.commands.push(OverlayCommand::Label {
            position,
            color,
            text: text.to_owned(),
        });
    }
}

/// A toolkit colour as a gizmo colour.
pub fn gizmo_color(color: Rgba) -> Color {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::new(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// A gizmo colour as a toolkit colour.
pub fn toolkit_color(color: Color) -> Rgba {
    Rgba::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    )
}

/// A point of the toolkit from a screen position.
fn point(position: [f32; 2]) -> Point {
    Point::new(position[0], position[1])
}

/// Paints recorded commands.
pub fn paint_commands<M>(cx: &mut PaintContext<'_, M>, commands: &[OverlayCommand], theme: &Theme) {
    for command in commands {
        match command {
            OverlayCommand::Line {
                from,
                to,
                color,
                thickness,
            } => cx.line(point(*from), point(*to), toolkit_color(*color), *thickness),
            OverlayCommand::Polyline {
                points,
                color,
                thickness,
            } => {
                let points: Vec<Point> = points.iter().copied().map(point).collect();
                cx.polyline(&points, toolkit_color(*color), *thickness, false);
            }
            OverlayCommand::Triangle { corners, color } => cx.triangle(
                point(corners[0]),
                point(corners[1]),
                point(corners[2]),
                toolkit_color(*color),
            ),
            OverlayCommand::Ring {
                center,
                radius,
                color,
                thickness,
            } => cx.circle_outline(point(*center), *radius, toolkit_color(*color), *thickness),
            OverlayCommand::Disc {
                center,
                radius,
                color,
            } => cx.circle(point(*center), *radius, toolkit_color(*color)),
            OverlayCommand::Rect {
                min,
                max,
                color,
                thickness,
            } => {
                let bounds = Rect::new(point(*min), Size::new(max[0] - min[0], max[1] - min[1]));
                if *thickness > 0.0 {
                    cx.stroke_rect(bounds, toolkit_color(*color), *thickness, 0.0);
                } else {
                    cx.fill_rect(bounds, toolkit_color(*color));
                }
            }
            OverlayCommand::Label {
                position,
                color,
                text,
            } => {
                cx.draw_text(point(*position), text, theme.small(), toolkit_color(*color));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Commands are kept in order.
    #[test]
    fn records_in_order() {
        let mut recorder = Recorder::default();
        recorder.line([0.0, 0.0], [1.0, 1.0], Color::new(1, 2, 3, 4), 2.0);
        recorder.text([5.0, 5.0], Color::default(), "X");
        assert_eq!(recorder.len(), 2);
        let commands = recorder.into_commands();
        assert!(matches!(commands[0], OverlayCommand::Line { .. }));
        assert!(matches!(commands[1], OverlayCommand::Label { .. }));
    }

    /// Colours survive the conversion to the toolkit and back.
    #[test]
    fn colors_round_trip() {
        let color = Color::new(10, 128, 255, 90);
        assert_eq!(gizmo_color(toolkit_color(color)), color);
    }
}
