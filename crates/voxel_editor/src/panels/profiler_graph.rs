//! The painted parts of the profiler panel: the graph of frame times and the
//! flame chart of the zones of one frame.

use std::rc::Rc;

use voxel_diagnostic::{Capture, Zone};
use voxel_gui::{Behavior, Canvas, Point, Rect, Rgba, Size, Styled, canvas, hsv_to_rgba};

use super::profiler::{Message, wrap};
use super::profiler_model::{
    BAR_WIDTH, FRAME_BUDGET_MS, FrameBand, SLOW_FRAME_MS, flame_bars, frame_band, graph_tooltip,
    graph_y, pack_lanes, visible_frames, zone_hue,
};
use crate::app::message::Message as AppMessage;

/// The height of the frame graph.
pub const GRAPH_HEIGHT: f32 = 96.0;
/// The height of a row of the flame chart.
pub const FLAME_ROW_HEIGHT: f32 = 18.0;

/// The part of a frame the graph draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphFrame {
    /// The frame number.
    pub index: u64,
    /// The frame thread's duration.
    pub cpu_ms: f64,
    /// The span of the graphics zones, 0 when there are none.
    pub gpu_ms: f64,
}

/// The colour of a frame bar of a band.
fn band_color(band: FrameBand, palette: &voxel_gui::Palette) -> Rgba {
    match band {
        FrameBand::Fast => palette.accent,
        FrameBand::OverBudget => palette.warning,
        FrameBand::Slow => palette.error,
    }
}

/// A graph of the newest frames as bars coloured by budget, with a line for the
/// graphics time of each, the 60 and 30 frames per second budgets, a tooltip on
/// hover and a click that pins the frame. `wake` asks for a new frame twice a
/// second so a live capture keeps moving.
pub fn frame_graph(
    frames: Vec<GraphFrame>,
    selected: Option<u64>,
    scale_ms: f64,
    wake: bool,
) -> Canvas<AppMessage> {
    canvas(Size::new(0.0, GRAPH_HEIGHT), move |cx, bounds: Rect| {
        let palette = cx.theme.palette;
        cx.fill_rect(bounds, palette.input_field);
        for budget in [FRAME_BUDGET_MS, SLOW_FRAME_MS] {
            let y = bounds.top() + graph_y(budget, scale_ms, bounds.height());
            cx.line(
                Point::new(bounds.left(), y),
                Point::new(bounds.right(), y),
                palette.border,
                1.0,
            );
        }
        let range = visible_frames(frames.len(), bounds.width());
        for (slot, frame) in frames[range].iter().enumerate() {
            let x0 = bounds.left() + slot as f32 * BAR_WIDTH;
            let x1 = x0 + BAR_WIDTH - 1.0;
            let top = bounds.top() + graph_y(frame.cpu_ms, scale_ms, bounds.height());
            let color = if selected == Some(frame.index) {
                palette.text
            } else {
                band_color(frame_band(frame.cpu_ms), &palette)
            };
            cx.fill_rect(
                Rect::from_xywh(x0, top, x1 - x0, bounds.bottom() - top),
                color,
            );
            if frame.gpu_ms > 0.0 {
                let y = bounds.top() + graph_y(frame.gpu_ms, scale_ms, bounds.height());
                cx.line(
                    Point::new(x0, y),
                    Point::new(x1 + 1.0, y),
                    palette.axis_z,
                    2.0,
                );
            }
            let index = frame.index;
            let tooltip: Rc<str> = graph_tooltip(index, frame.cpu_ms, frame.gpu_ms).into();
            cx.region(
                Rect::from_xywh(x0, bounds.top(), BAR_WIDTH, bounds.height()),
                Behavior {
                    click: Some(Rc::new(move |_| Some(wrap(Message::SelectFrame(index))))),
                    tooltip: Some(tooltip),
                    ..Behavior::default()
                },
            );
        }
        if wake {
            cx.request_wake(cx.now() + std::time::Duration::from_millis(500));
        }
    })
    .w_full()
}

/// The zones of a track as named bars.
struct FlameZone {
    /// The zone.
    zone: Zone,
    /// The text of its name.
    name: String,
}

/// The height a flame chart of zones takes.
pub fn flame_height(zones: &[Zone]) -> f32 {
    pack_lanes(zones).count as f32 * FLAME_ROW_HEIGHT
}

/// A flame chart: the zones as bars scaled so `span_ms` fills the width, one row
/// per nesting level and per overlapping lane, coloured by name, labelled when
/// wide enough, with the duration in a tooltip.
pub fn flame_chart(capture: &Capture, zones: &[Zone], span_ms: f64) -> Canvas<AppMessage> {
    let entries: Vec<FlameZone> = zones
        .iter()
        .map(|zone| FlameZone {
            zone: *zone,
            name: capture.name(zone.name).to_owned(),
        })
        .collect();
    let height = flame_height(zones);
    canvas(Size::new(0.0, height), move |cx, bounds: Rect| {
        let theme = cx.theme;
        let font = theme.small();
        let plain: Vec<Zone> = entries.iter().map(|entry| entry.zone).collect();
        let (bars, _) = flame_bars(&plain, span_ms, bounds.width());
        for bar in bars {
            let entry = &entries[bar.zone];
            let rect = Rect::from_xywh(
                bounds.left() + bar.x0,
                bounds.top() + bar.row as f32 * FLAME_ROW_HEIGHT,
                bar.x1 - bar.x0,
                FLAME_ROW_HEIGHT - 1.0,
            );
            cx.fill_rect(rect, hsv_to_rgba(zone_hue(&entry.name), 0.45, 0.70, 1.0));
            let run = cx.shape(&entry.name, font);
            if rect.width() > run.width + 4.0 {
                let origin = Point::new(
                    rect.left() + 2.0,
                    rect.top() + ((rect.height() - run.height) * 0.5).floor(),
                );
                cx.draw_run(origin, &run, theme.palette.text);
            }
            cx.region(
                rect,
                Behavior {
                    tooltip: Some(
                        format!("{}\n{:.3} ms", entry.name, entry.zone.duration_ms).into(),
                    ),
                    ..Behavior::default()
                },
            );
        }
    })
    .w_full()
    .h(height)
}
