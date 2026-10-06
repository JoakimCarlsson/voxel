//! The gradient editor widget: a canvas that draws a colour ramp over a
//! checkerboard with a marker per stop, and the pure rules that turn its
//! pointer events into edits of the gradient.

use std::rc::Rc;

use voxel_document::{GRADIENT_MAX_STOPS, Gradient, ParticleColor};
use voxel_gui::{
    Behavior, Canvas, CursorShape, DragEvent, DragPhase, Fill, PaintContext, Point, Rect, Rgba,
    Size, Styled, canvas,
};

use super::edit::{
    GradientMove, erase_gradient_stop, insert_gradient_stop, move_gradient_stop, nearest_stop,
    sample_gradient,
};

/// The height of the colour bar.
const BAR_HEIGHT: f32 = 18.0;
/// The height of the stop markers under the bar.
const MARKER_HEIGHT: f32 = 9.0;
/// The half width of a stop marker.
const MARKER_HALF_WIDTH: f32 = 5.0;
/// The narrowest a gradient bar gets.
const MIN_WIDTH: f32 = 60.0;
/// The side of a checkerboard square.
const CHECKER: f32 = 6.0;
/// The light squares of the checkerboard.
const CHECKER_LIGHT: Rgba = Rgba::new(150.0 / 255.0, 150.0 / 255.0, 150.0 / 255.0, 1.0);
/// The dark squares of the checkerboard.
const CHECKER_DARK: Rgba = Rgba::new(100.0 / 255.0, 100.0 / 255.0, 100.0 / 255.0, 1.0);

/// The horizontal extent of a gradient bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientBar {
    /// The left edge in pixels.
    pub left: f32,
    /// The width in pixels.
    pub width: f32,
}

impl GradientBar {
    /// The offset of a horizontal position, clamped to 0 to 1.
    pub fn offset_at(&self, x: f32) -> f32 {
        ((x - self.left) / self.width.max(1.0)).clamp(0.0, 1.0)
    }
}

/// What the pointer did on a gradient bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientEvent {
    /// The primary button went down: pick the stop under the pointer.
    Press {
        /// The bar.
        bar: GradientBar,
        /// The horizontal position of the pointer.
        x: f32,
    },
    /// The pointer moved with the button held.
    Move {
        /// The bar.
        bar: GradientBar,
        /// The horizontal position of the pointer.
        x: f32,
    },
    /// The button went up or the drag was abandoned.
    Release,
    /// A double click: add a stop where there is none.
    Insert {
        /// The bar.
        bar: GradientBar,
        /// The horizontal position of the pointer.
        x: f32,
    },
    /// A secondary click: remove the stop under the pointer.
    Erase {
        /// The bar.
        bar: GradientBar,
        /// The horizontal position of the pointer.
        x: f32,
    },
}

/// The selection and drag of one gradient editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GradientUi {
    /// The stop whose colour is edited below the bar.
    pub selected: Option<usize>,
    /// The stop being dragged.
    pub dragging: Option<usize>,
}

impl GradientUi {
    /// The selected stop when it still exists.
    pub fn selected_in(&self, gradient: &Gradient) -> Option<usize> {
        self.selected.filter(|index| *index < gradient.stops.len())
    }
}

/// Applies a pointer event to a gradient and its selection. Returns whether
/// the gradient changed.
pub fn apply_gradient_event(
    gradient: &mut Gradient,
    ui: &mut GradientUi,
    event: GradientEvent,
) -> bool {
    match event {
        GradientEvent::Press { bar, x } => {
            if let Some(hit) = nearest_stop(gradient, bar.left, bar.width, x) {
                ui.selected = Some(hit);
                ui.dragging = Some(hit);
            }
            false
        }
        GradientEvent::Move { bar, x } => {
            let Some(index) = ui.dragging else {
                return false;
            };
            let before = gradient.clone();
            let placed = move_gradient_stop(
                gradient,
                GradientMove {
                    index,
                    offset: bar.offset_at(x),
                },
            );
            ui.dragging = Some(placed);
            ui.selected = Some(placed);
            *gradient != before
        }
        GradientEvent::Release => {
            ui.dragging = None;
            false
        }
        GradientEvent::Insert { bar, x } => {
            if nearest_stop(gradient, bar.left, bar.width, x).is_some()
                || gradient.stops.len() >= GRADIENT_MAX_STOPS
            {
                return false;
            }
            let placed = insert_gradient_stop(gradient, bar.offset_at(x));
            ui.selected = Some(placed);
            ui.dragging = Some(placed);
            true
        }
        GradientEvent::Erase { bar, x } => {
            let Some(hit) = nearest_stop(gradient, bar.left, bar.width, x) else {
                return false;
            };
            erase_gradient_stop(gradient, hit);
            ui.selected = None;
            ui.dragging = None;
            true
        }
    }
}

/// The colour of a particle colour as the toolkit paints it, channels clamped.
pub fn particle_rgba(value: ParticleColor) -> Rgba {
    Rgba::new(
        value.color.r.clamp(0.0, 1.0),
        value.color.g.clamp(0.0, 1.0),
        value.color.b.clamp(0.0, 1.0),
        value.alpha.clamp(0.0, 1.0),
    )
}

/// Paints a checkerboard as the backdrop of translucent colours.
fn paint_checker<M>(cx: &mut PaintContext<'_, M>, bounds: Rect) {
    cx.fill_rect(bounds, CHECKER_LIGHT);
    let columns = (bounds.width() / CHECKER).ceil() as u32;
    let rows = (bounds.height() / CHECKER).ceil() as u32;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let x = bounds.left() + column as f32 * CHECKER;
            let y = bounds.top() + row as f32 * CHECKER;
            let square = Rect::from_min_max(
                Point::new(x, y),
                Point::new(
                    (x + CHECKER).min(bounds.right()),
                    (y + CHECKER).min(bounds.bottom()),
                ),
            );
            cx.fill_rect(square, CHECKER_DARK);
        }
    }
}

/// Paints the gradient as one blended quad per span between stops; an empty
/// gradient is white.
fn paint_ramp<M>(cx: &mut PaintContext<'_, M>, bounds: Rect, gradient: &Gradient) {
    paint_checker(cx, bounds);
    if gradient.stops.is_empty() {
        cx.fill_rect(bounds, Rgba::WHITE);
        return;
    }
    let mut edges = vec![0.0_f32];
    edges.extend(
        gradient
            .stops
            .iter()
            .map(|stop| stop.offset.clamp(0.0, 1.0)),
    );
    edges.push(1.0);
    for pair in edges.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to <= from {
            continue;
        }
        let span = Rect::from_min_max(
            Point::new(bounds.left() + from * bounds.width(), bounds.top()),
            Point::new(bounds.left() + to * bounds.width(), bounds.bottom()),
        );
        let left = particle_rgba(sample_gradient(gradient, from));
        let right = particle_rgba(sample_gradient(gradient, to));
        cx.fill_rect(span, Fill::Horizontal(left, right));
    }
}

/// Paints the bar, its border and a marker under each stop.
fn paint_gradient<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    gradient: &Gradient,
    selected: Option<usize>,
) {
    let palette = cx.theme.palette;
    let bar = Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), BAR_HEIGHT);
    paint_ramp(cx, bar, gradient);
    cx.stroke_rect(bar, palette.border, 1.0, 0.0);
    for (index, stop) in gradient.stops.iter().enumerate() {
        let x = bounds.left() + stop.offset.clamp(0.0, 1.0) * bounds.width();
        let color = if Some(index) == selected {
            palette.accent
        } else {
            palette.text_secondary
        };
        cx.triangle(
            Point::new(x, bar.bottom()),
            Point::new(x - MARKER_HALF_WIDTH, bar.bottom() + MARKER_HEIGHT),
            Point::new(x + MARKER_HALF_WIDTH, bar.bottom() + MARKER_HEIGHT),
            color,
        );
    }
}

/// The behaviour of a gradient bar: a drag that starts at the press, double
/// click to add, secondary click to remove.
fn gradient_behavior<M: 'static>(
    bar: GradientBar,
    emit: &Rc<dyn Fn(GradientEvent) -> M>,
) -> Behavior<M> {
    let drag = emit.clone();
    let insert = emit.clone();
    let erase = emit.clone();
    Behavior {
        drag_threshold: Some(0.0),
        drag: Some(Rc::new(move |event: DragEvent| {
            let x = event.position.x;
            Some(drag(match event.phase {
                DragPhase::Start => GradientEvent::Press { bar, x },
                DragPhase::Move => GradientEvent::Move { bar, x },
                DragPhase::End | DragPhase::Cancel => GradientEvent::Release,
            }))
        })),
        double_click: Some(Rc::new(move |event| {
            Some(insert(GradientEvent::Insert {
                bar,
                x: event.position.x,
            }))
        })),
        secondary_click: Some(Rc::new(move |event| {
            Some(erase(GradientEvent::Erase {
                bar,
                x: event.position.x,
            }))
        })),
        cursor: Some(CursorShape::Hand),
        ..Behavior::default()
    }
}

/// A gradient canvas showing `gradient` with the stop `selected` highlighted;
/// `emit` turns what the pointer does into a message.
pub fn gradient_canvas<M: 'static>(
    gradient: Gradient,
    selected: Option<usize>,
    emit: Rc<dyn Fn(GradientEvent) -> M>,
) -> Canvas<M> {
    canvas(
        Size::new(MIN_WIDTH, BAR_HEIGHT + MARKER_HEIGHT),
        move |cx, bounds| {
            paint_gradient(cx, bounds, &gradient, selected);
            let bar = GradientBar {
                left: bounds.left(),
                width: bounds.width(),
            };
            cx.region(bounds, gradient_behavior(bar, &emit));
        },
    )
    .w_full()
    .h(BAR_HEIGHT + MARKER_HEIGHT)
}

#[cfg(test)]
mod tests {
    use voxel_document::{Color, GradientStop};

    use super::*;

    /// A bar from x = 0 to 100.
    const BAR: GradientBar = GradientBar {
        left: 0.0,
        width: 100.0,
    };

    /// A white stop at an offset.
    fn stop(offset: f32) -> GradientStop {
        GradientStop {
            offset,
            value: ParticleColor {
                color: Color {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                },
                alpha: 1.0,
            },
        }
    }

    /// A gradient with stops at 0.2 and 0.8.
    fn two_stops() -> Gradient {
        Gradient {
            stops: vec![stop(0.2), stop(0.8)],
        }
    }

    /// Pressing on a stop selects it and moving drags it across the other
    /// stop, reordering them.
    #[test]
    fn dragging_a_stop_reorders() {
        let mut gradient = two_stops();
        let mut ui = GradientUi::default();
        let press = GradientEvent::Press { bar: BAR, x: 21.0 };
        assert!(!apply_gradient_event(&mut gradient, &mut ui, press));
        assert_eq!(ui.selected, Some(0));
        let moved = GradientEvent::Move { bar: BAR, x: 90.0 };
        assert!(apply_gradient_event(&mut gradient, &mut ui, moved));
        assert_eq!(ui.selected, Some(1));
        assert_eq!(ui.dragging, Some(1));
        assert!((gradient.stops[1].offset - 0.9).abs() < 1e-6);
        assert!((gradient.stops[0].offset - 0.8).abs() < 1e-6);
        apply_gradient_event(&mut gradient, &mut ui, GradientEvent::Release);
        assert_eq!(ui.dragging, None);
        assert_eq!(ui.selected, Some(1));
    }

    /// A press away from every stop keeps the selection.
    #[test]
    fn press_on_empty_space_keeps_selection() {
        let mut gradient = two_stops();
        let mut ui = GradientUi {
            selected: Some(1),
            dragging: None,
        };
        let press = GradientEvent::Press { bar: BAR, x: 50.0 };
        apply_gradient_event(&mut gradient, &mut ui, press);
        assert_eq!(ui.selected, Some(1));
        assert_eq!(ui.dragging, None);
    }

    /// A double click adds a stop coloured by the ramp and selects it, but not
    /// on top of a stop or past the limit.
    #[test]
    fn double_click_inserts() {
        let mut gradient = two_stops();
        let mut ui = GradientUi::default();
        let on_stop = GradientEvent::Insert { bar: BAR, x: 20.0 };
        assert!(!apply_gradient_event(&mut gradient, &mut ui, on_stop));
        let between = GradientEvent::Insert { bar: BAR, x: 50.0 };
        assert!(apply_gradient_event(&mut gradient, &mut ui, between));
        assert_eq!(gradient.stops.len(), 3);
        assert_eq!(ui.selected, Some(1));
        assert_eq!(ui.dragging, Some(1));
        let mut full = Gradient {
            stops: (0..GRADIENT_MAX_STOPS)
                .map(|index| stop(index as f32 / GRADIENT_MAX_STOPS as f32))
                .collect(),
        };
        let far = GradientEvent::Insert { bar: BAR, x: 99.0 };
        assert!(!apply_gradient_event(&mut full, &mut ui, far));
    }

    /// A secondary click removes the stop under it and clears the selection.
    #[test]
    fn secondary_click_erases() {
        let mut gradient = two_stops();
        let mut ui = GradientUi {
            selected: Some(0),
            dragging: None,
        };
        let miss = GradientEvent::Erase { bar: BAR, x: 50.0 };
        assert!(!apply_gradient_event(&mut gradient, &mut ui, miss));
        let hit = GradientEvent::Erase { bar: BAR, x: 80.0 };
        assert!(apply_gradient_event(&mut gradient, &mut ui, hit));
        assert_eq!(gradient.stops.len(), 1);
        assert_eq!(ui.selected, None);
    }

    /// A stale selection past the end is dropped when read.
    #[test]
    fn stale_selection_is_ignored() {
        let ui = GradientUi {
            selected: Some(5),
            dragging: None,
        };
        assert_eq!(ui.selected_in(&two_stops()), None);
    }

    /// Colours are clamped as painted.
    #[test]
    fn colours_are_clamped() {
        let value = ParticleColor {
            color: Color {
                r: 2.0,
                g: -1.0,
                b: 0.5,
            },
            alpha: 3.0,
        };
        assert_eq!(particle_rgba(value), Rgba::new(1.0, 0.0, 0.5, 1.0));
    }
}
