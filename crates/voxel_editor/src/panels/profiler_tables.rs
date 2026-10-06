//! The tables of the profiler panel: zone trees, the summary and the counters.

use voxel_diagnostic::capture::{CounterStatistic, Statistic};
use voxel_diagnostic::{Capture, Frame, Zone};
use voxel_gui::{
    Column, Element, FocusId, Interactive, Styled, TableHandle, Tone, div, h_flex, icon, icons,
    table, table_row, text,
};

use super::profiler::{Message, TreeKind, wrap};
use super::profiler_model::{
    SummaryRow, ZoneLayout, counter_label, group_counters, summary_rows, time_zones, track_label,
    zone_rows,
};
use crate::app::message::Message as AppMessage;

/// The height of a table row.
pub const ROW_HEIGHT: f32 = 20.0;
/// The room a table header takes.
pub const HEADER_HEIGHT: f32 = 28.0;
/// The indent of one nesting level.
const INDENT: f32 = 14.0;

/// A boxed cell.
type Cell = Box<dyn Element<AppMessage>>;

/// A cell of plain text.
fn cell(content: impl Into<String>) -> Cell {
    Box::new(text(content.into()).small())
}

/// A number cell with `places` decimals.
fn number(value: f64, places: usize) -> Cell {
    cell(format!("{value:.places$}"))
}

/// The height a table of `rows` rows needs.
pub fn table_height(rows: usize) -> f32 {
    HEADER_HEIGHT + rows as f32 * ROW_HEIGHT + 2.0
}

/// The data of one row of a zone table.
struct ZoneLine {
    /// The layout node.
    node: usize,
    /// The nesting depth.
    depth: usize,
    /// Whether the node has children.
    has_children: bool,
    /// Whether they are shown.
    open: bool,
    /// The zone's name.
    name: String,
    /// The columns after the name.
    values: [f64; 4],
}

/// The label cell of a tree row: indent, chevron and name.
fn tree_label(depth: usize, has_children: bool, open: bool, name: String) -> Cell {
    let glyph = if !has_children {
        None
    } else if open {
        Some(icons::DOWN)
    } else {
        Some(icons::CHEVRON_RIGHT)
    };
    Box::new(
        h_flex()
            .items_center()
            .gap(4.0)
            .child(div().w(depth as f32 * INDENT))
            .child(match glyph {
                Some(glyph) => Box::new(icon(glyph).size(12.0)) as Cell,
                None => Box::new(div().w(12.0)) as Cell,
            })
            .child(text(name).small()),
    )
}

/// A table of the zones of one frame, merged by name and nested by parent.
/// Returns the table and its height.
pub fn zone_table(
    id: &'static str,
    state: TableHandle,
    capture: &Capture,
    layout: &mut ZoneLayout,
    toggled: &std::collections::HashSet<usize>,
    kind: TreeKind,
    zones: &[Zone],
    frame_ms: f64,
) -> (impl Element<AppMessage> + use<>, f32) {
    let placed = layout.place(zones);
    let timings = time_zones(layout.len(), zones, &placed);
    let lines: Vec<ZoneLine> = zone_rows(layout, toggled)
        .into_iter()
        .map(|row| {
            let timing = timings[row.node];
            let share = if frame_ms > 0.0 {
                timing.total_ms / frame_ms * 100.0
            } else {
                0.0
            };
            ZoneLine {
                node: row.node,
                depth: row.depth,
                has_children: row.has_children,
                open: row.open,
                name: capture.name(layout.node(row.node).name).to_owned(),
                values: [
                    timing.total_ms,
                    timing.self_ms(),
                    share,
                    f64::from(timing.calls),
                ],
            }
        })
        .collect();
    let height = table_height(lines.len());
    let columns = vec![
        Column::stretch("Zone", 4.0),
        Column::stretch("ms", 1.0).right_aligned(),
        Column::stretch("Self ms", 1.0).right_aligned(),
        Column::stretch("Share", 1.0).right_aligned(),
        Column::stretch("Calls", 1.0).right_aligned(),
    ];
    let count = lines.len();
    let built = table(
        FocusId::named(id),
        state,
        columns,
        count,
        ROW_HEIGHT,
        move |index| {
            let line = &lines[index];
            let row = table_row([
                tree_label(line.depth, line.has_children, line.open, line.name.clone()),
                number(line.values[0], 3),
                number(line.values[1], 3),
                cell(format!("{:.1}%", line.values[2])),
                cell(format!("{}", line.values[3] as u32)),
            ]);
            if line.has_children {
                row.on_click(wrap(Message::ToggleNode(kind, line.node)))
            } else {
                row
            }
        },
    )
    .h(height);
    (built, height)
}

/// The rows of the summary table that pass the filter, with its height.
pub fn summary_table(
    state: TableHandle,
    zones: Vec<Statistic>,
    filter: &str,
) -> (impl Element<AppMessage> + use<>, usize) {
    let rows = summary_rows(&zones, filter);
    let count = rows.len();
    let columns = vec![
        Column::stretch("Zone", 4.0),
        Column::stretch("Mean", 1.0).right_aligned(),
        Column::stretch("Self", 1.0).right_aligned(),
        Column::stretch("p50", 1.0).right_aligned(),
        Column::stretch("p95", 1.0).right_aligned(),
        Column::stretch("p99", 1.0).right_aligned(),
        Column::stretch("Max", 1.0).right_aligned(),
        Column::stretch("Calls", 1.0).right_aligned(),
    ];
    let built = table(
        FocusId::named("profiler summary"),
        state,
        columns,
        count,
        ROW_HEIGHT,
        move |index| match rows[index] {
            SummaryRow::Track(track) => table_row([
                Box::new(text(track_label(track)).small().tone(Tone::Accent)) as Cell,
                cell(""),
            ]),
            SummaryRow::Zone(at) => {
                let statistic = &zones[at];
                let name: Cell = Box::new(
                    h_flex()
                        .child(div().w(statistic.depth as f32 * INDENT))
                        .child(text(statistic.name.clone()).small()),
                );
                table_row([
                    name,
                    number(statistic.mean_ms, 3),
                    number(statistic.self_ms, 3),
                    number(statistic.p50_ms, 3),
                    number(statistic.p95_ms, 3),
                    number(statistic.p99_ms, 3),
                    number(statistic.max_ms, 3),
                    number(statistic.calls, 2),
                ])
            }
        },
    )
    .striped();
    (built, count)
}

/// The counters table, grouped by name prefix, with the value in the shown frame.
pub fn counters_table(
    state: TableHandle,
    capture: &Capture,
    frame: &Frame,
    counters: Vec<CounterStatistic>,
) -> impl Element<AppMessage> + use<> {
    let groups = group_counters(&counters);
    let mut lines: Vec<(Option<usize>, String)> = Vec::new();
    for (name, range) in groups {
        lines.push((None, name));
        lines.extend(range.map(|index| (Some(index), String::new())));
    }
    let values: Vec<Option<f64>> = counters
        .iter()
        .map(|counter| {
            frame
                .counters
                .iter()
                .find(|entry| capture.name(entry.name) == counter.name)
                .map(|entry| entry.value)
        })
        .collect();
    let columns = vec![
        Column::stretch("Counter", 3.0),
        Column::stretch("Frame", 1.0).right_aligned(),
        Column::stretch("Mean", 1.0).right_aligned(),
        Column::stretch("Min", 1.0).right_aligned(),
        Column::stretch("Max", 1.0).right_aligned(),
    ];
    let count = lines.len();
    table(
        FocusId::named("profiler counters"),
        state,
        columns,
        count,
        ROW_HEIGHT,
        move |index| match &lines[index] {
            (None, group) => {
                table_row([Box::new(text(group.clone()).small().tone(Tone::Accent)) as Cell])
            }
            (Some(at), _) => {
                let counter = &counters[*at];
                let label: Cell = Box::new(
                    h_flex()
                        .child(div().w(INDENT))
                        .child(text(counter_label(&counter.name).to_owned()).small()),
                );
                table_row([
                    label,
                    values[*at].map_or_else(|| cell(""), |value| number(value, 2)),
                    number(counter.mean, 2),
                    number(counter.min, 2),
                    number(counter.max, 2),
                ])
            }
        },
    )
}
