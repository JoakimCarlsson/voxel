//! The curve editor widget: a canvas that draws a lifetime curve with its grid
//! and draggable points, and the pure rules that turn its pointer events into
//! edits of the curve.

use std::rc::Rc;

use voxel_document::{CURVE_MAX_POINTS, Curve};
use voxel_gui::{
    Behavior, Canvas, CursorShape, DragEvent, DragPhase, PaintContext, Point, Rect, Size, Styled,
    canvas,
};

use super::edit::{
    CurveCanvas, CurveRange, ScreenPoint, erase_curve_point, insert_curve_point, move_curve_point,
    sample_curve,
};

/// The height of the curve canvas in logical pixels.
pub const CURVE_HEIGHT: f32 = 84.0;
/// The narrowest a curve canvas gets.
const MIN_WIDTH: f32 = 60.0;
/// The radius of a curve point.
const POINT_RADIUS: f32 = 4.0;
/// The extra radius of the point under the pointer or being dragged.
const ACTIVE_GROWTH: f32 = 1.5;
/// The number of line segments the sampled curve is drawn with.
const SAMPLES: usize = 64;
/// The number of vertical grid divisions.
const GRID_COLUMNS: u32 = 4;
/// The opacity of the grid lines.
const GRID_ALPHA: f32 = 0.6;
/// The rounding of the canvas.
const RADIUS: f32 = 3.0;

/// What the pointer did on a curve canvas, with the canvas it happened on so
/// the receiver needs no layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurveEvent {
    /// The primary button went down: pick the point under the pointer.
    Press {
        /// The canvas.
        canvas: CurveCanvas,
        /// Where the pointer is.
        at: ScreenPoint,
    },
    /// The pointer moved with the button held.
    Move {
        /// The canvas.
        canvas: CurveCanvas,
        /// Where the pointer is.
        at: ScreenPoint,
    },
    /// The button went up or the drag was abandoned.
    Release,
    /// A double click: add a point where there is none.
    Insert {
        /// The canvas.
        canvas: CurveCanvas,
        /// Where the pointer is.
        at: ScreenPoint,
    },
    /// A secondary click: remove the point under the pointer.
    Erase {
        /// The canvas.
        canvas: CurveCanvas,
        /// Where the pointer is.
        at: ScreenPoint,
    },
}

/// Applies a pointer event to a curve and the index of the point being
/// dragged. Returns whether the curve changed.
pub fn apply_curve_event(
    curve: &mut Curve,
    dragging: &mut Option<usize>,
    event: CurveEvent,
) -> bool {
    match event {
        CurveEvent::Press { canvas, at } => {
            *dragging = canvas.nearest_point(curve, at);
            false
        }
        CurveEvent::Move { canvas, at } => match *dragging {
            Some(index) if index < curve.points.len() => {
                let before = curve.points[index];
                move_curve_point(curve, index, canvas.to_point(at));
                curve.points[index] != before
            }
            _ => false,
        },
        CurveEvent::Release => {
            *dragging = None;
            false
        }
        CurveEvent::Insert { canvas, at } => {
            if canvas.nearest_point(curve, at).is_some() || curve.points.len() >= CURVE_MAX_POINTS {
                return false;
            }
            *dragging = Some(insert_curve_point(curve, canvas.to_point(at)));
            true
        }
        CurveEvent::Erase { canvas, at } => {
            let Some(index) = canvas.nearest_point(curve, at) else {
                return false;
            };
            erase_curve_point(curve, index);
            *dragging = None;
            true
        }
    }
}

/// The canvas geometry of the bounds a curve editor was laid out in.
fn canvas_of(bounds: Rect, range: CurveRange) -> CurveCanvas {
    CurveCanvas {
        min: ScreenPoint::new(bounds.left(), bounds.top()),
        size: ScreenPoint::new(bounds.width(), bounds.height()),
        range,
    }
}

/// A pixel position as the curve math reads it.
fn screen_of(point: Point) -> ScreenPoint {
    ScreenPoint::new(point.x, point.y)
}

/// A curve point's position as the toolkit reads it.
fn point_of(screen: ScreenPoint) -> Point {
    Point::new(screen.x, screen.y)
}

/// Paints the background, grid, sampled curve and points of a curve editor.
fn paint_curve<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    curve: &Curve,
    geometry: &CurveCanvas,
    highlighted: Option<usize>,
) {
    let palette = cx.theme.palette;
    cx.rect(
        bounds,
        &voxel_gui::RectStyle::filled(palette.input_field).rounded(RADIUS),
    );
    for line in 1..GRID_COLUMNS {
        let x = bounds.left() + bounds.width() * line as f32 / GRID_COLUMNS as f32;
        cx.line(
            Point::new(x, bounds.top()),
            Point::new(x, bounds.bottom()),
            palette.border.alpha(GRID_ALPHA),
            1.0,
        );
    }
    for value in [0.0_f32, 1.0] {
        if value > geometry.range.low && value < geometry.range.high {
            let y = geometry
                .to_screen(voxel_document::CurvePoint { offset: 0.0, value })
                .y;
            cx.line(
                Point::new(bounds.left(), y),
                Point::new(bounds.right(), y),
                palette.border,
                1.0,
            );
        }
    }
    let stroke = if curve.points.is_empty() {
        palette.text_disabled
    } else {
        palette.accent
    };
    let samples: Vec<Point> = (0..=SAMPLES)
        .map(|sample| {
            let offset = sample as f32 / SAMPLES as f32;
            point_of(geometry.to_screen(voxel_document::CurvePoint {
                offset,
                value: sample_curve(curve, offset),
            }))
        })
        .collect();
    cx.with_clip(bounds, |cx| cx.polyline(&samples, stroke, 2.0, false));
    for (index, point) in curve.points.iter().enumerate() {
        let active = Some(index) == highlighted;
        cx.circle(
            point_of(geometry.to_screen(*point)),
            if active {
                POINT_RADIUS + ACTIVE_GROWTH
            } else {
                POINT_RADIUS
            },
            if active { palette.text } else { palette.accent },
        );
    }
    cx.stroke_rect(bounds, palette.border, 1.0, RADIUS);
}

/// The behaviour of a curve canvas: a drag that starts at the press, double
/// click to add, secondary click to remove.
fn curve_behavior<M: 'static>(
    geometry: CurveCanvas,
    emit: &Rc<dyn Fn(CurveEvent) -> M>,
    tooltip: Option<Rc<str>>,
) -> Behavior<M> {
    let drag = emit.clone();
    let insert = emit.clone();
    let erase = emit.clone();
    Behavior {
        drag_threshold: Some(0.0),
        drag: Some(Rc::new(move |event: DragEvent| {
            let at = screen_of(event.position);
            Some(drag(match event.phase {
                DragPhase::Start => CurveEvent::Press {
                    canvas: geometry,
                    at,
                },
                DragPhase::Move => CurveEvent::Move {
                    canvas: geometry,
                    at,
                },
                DragPhase::End | DragPhase::Cancel => CurveEvent::Release,
            }))
        })),
        double_click: Some(Rc::new(move |event| {
            Some(insert(CurveEvent::Insert {
                canvas: geometry,
                at: screen_of(event.position),
            }))
        })),
        secondary_click: Some(Rc::new(move |event| {
            Some(erase(CurveEvent::Erase {
                canvas: geometry,
                at: screen_of(event.position),
            }))
        })),
        cursor: Some(CursorShape::Hand),
        tooltip,
        ..Behavior::default()
    }
}

/// A curve canvas showing `curve` over the value range `range`. `active` is
/// the point being dragged; `emit` turns what the pointer does into a message.
pub fn curve_canvas<M: 'static>(
    curve: Curve,
    range: CurveRange,
    active: Option<usize>,
    emit: Rc<dyn Fn(CurveEvent) -> M>,
) -> Canvas<M> {
    canvas(Size::new(MIN_WIDTH, CURVE_HEIGHT), move |cx, bounds| {
        let geometry = canvas_of(bounds, range);
        let hovered = cx
            .pointer()
            .filter(|pointer| bounds.contains(*pointer))
            .and_then(|pointer| geometry.nearest_point(&curve, screen_of(pointer)));
        let highlighted = active.or(hovered);
        paint_curve(cx, bounds, &curve, &geometry, highlighted);
        let tooltip = hovered
            .and_then(|index| curve.points.get(index))
            .map(|point| Rc::from(format!("{:.2}: {:.3}", point.offset, point.value)));
        cx.region(bounds, curve_behavior(geometry, &emit, tooltip));
    })
    .w_full()
    .h(CURVE_HEIGHT)
}

#[cfg(test)]
mod tests {
    use voxel_document::CurvePoint;

    use super::*;

    /// A 100 by 100 canvas at the origin showing 0 to 1.
    fn unit_canvas() -> CurveCanvas {
        CurveCanvas {
            min: ScreenPoint::new(0.0, 0.0),
            size: ScreenPoint::new(100.0, 100.0),
            range: CurveRange::new(0.0, 1.0),
        }
    }

    /// A curve with a point at the middle of the canvas.
    fn middle_curve() -> Curve {
        Curve {
            points: vec![CurvePoint {
                offset: 0.5,
                value: 0.5,
            }],
            ..Curve::default()
        }
    }

    /// Pressing near a point picks it and moving drags it; releasing drops it.
    #[test]
    fn press_move_release_drags_a_point() {
        let canvas = unit_canvas();
        let mut curve = middle_curve();
        let mut dragging = None;
        let press = CurveEvent::Press {
            canvas,
            at: ScreenPoint::new(52.0, 50.0),
        };
        assert!(!apply_curve_event(&mut curve, &mut dragging, press));
        assert_eq!(dragging, Some(0));
        let moved = CurveEvent::Move {
            canvas,
            at: ScreenPoint::new(80.0, 20.0),
        };
        assert!(apply_curve_event(&mut curve, &mut dragging, moved));
        assert_eq!(
            curve.points[0],
            CurvePoint {
                offset: 0.8,
                value: 0.8
            }
        );
        assert!(!apply_curve_event(&mut curve, &mut dragging, moved));
        apply_curve_event(&mut curve, &mut dragging, CurveEvent::Release);
        assert_eq!(dragging, None);
        assert!(!apply_curve_event(&mut curve, &mut dragging, moved));
    }

    /// A press away from every point picks nothing.
    #[test]
    fn press_on_empty_space_picks_nothing() {
        let mut curve = middle_curve();
        let mut dragging = Some(0);
        let press = CurveEvent::Press {
            canvas: unit_canvas(),
            at: ScreenPoint::new(5.0, 5.0),
        };
        apply_curve_event(&mut curve, &mut dragging, press);
        assert_eq!(dragging, None);
    }

    /// A double click adds a point on empty space and starts dragging it, but
    /// not on top of a point.
    #[test]
    fn double_click_inserts_on_empty_space_only() {
        let canvas = unit_canvas();
        let mut curve = middle_curve();
        let mut dragging = None;
        let on_point = CurveEvent::Insert {
            canvas,
            at: ScreenPoint::new(50.0, 50.0),
        };
        assert!(!apply_curve_event(&mut curve, &mut dragging, on_point));
        let away = CurveEvent::Insert {
            canvas,
            at: ScreenPoint::new(10.0, 90.0),
        };
        assert!(apply_curve_event(&mut curve, &mut dragging, away));
        assert_eq!(curve.points.len(), 2);
        assert_eq!(dragging, Some(0));
        assert!((curve.points[0].offset - 0.1).abs() < 1e-6);
    }

    /// A curve at its point limit takes no more points.
    #[test]
    fn insert_stops_at_the_limit() {
        let mut curve = Curve {
            points: (0..CURVE_MAX_POINTS)
                .map(|index| CurvePoint {
                    offset: index as f32 / CURVE_MAX_POINTS as f32,
                    value: 0.0,
                })
                .collect(),
            ..Curve::default()
        };
        let mut dragging = None;
        let event = CurveEvent::Insert {
            canvas: unit_canvas(),
            at: ScreenPoint::new(97.0, 50.0),
        };
        assert!(!apply_curve_event(&mut curve, &mut dragging, event));
        assert_eq!(curve.points.len(), CURVE_MAX_POINTS);
    }

    /// A secondary click removes the point under it and ends a drag.
    #[test]
    fn secondary_click_erases() {
        let canvas = unit_canvas();
        let mut curve = middle_curve();
        let mut dragging = Some(0);
        let miss = CurveEvent::Erase {
            canvas,
            at: ScreenPoint::new(5.0, 5.0),
        };
        assert!(!apply_curve_event(&mut curve, &mut dragging, miss));
        let hit = CurveEvent::Erase {
            canvas,
            at: ScreenPoint::new(51.0, 49.0),
        };
        assert!(apply_curve_event(&mut curve, &mut dragging, hit));
        assert!(curve.points.is_empty());
        assert_eq!(dragging, None);
    }
}
