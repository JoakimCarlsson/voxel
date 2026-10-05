//! The logic of the profiler panel that needs no interface: the merged zone
//! tree, which frame is shown, when the summary is recomputed, lane packing of
//! the timeline, the geometry of the frame graph and the statistics lines.

use std::collections::HashSet;
use std::ops::Range;

use voxel_diagnostic::capture::{CounterStatistic, Distribution, Statistic, Summary};
use voxel_diagnostic::{Capture, Frame, Track, Zone};

/// The width of one frame bar of the graph in pixels.
pub const BAR_WIDTH: f32 = 3.0;
/// The duration of a frame at 60 frames per second.
pub const FRAME_BUDGET_MS: f64 = 1000.0 / 60.0;
/// The duration of a frame at 30 frames per second.
pub const SLOW_FRAME_MS: f64 = 1000.0 / 30.0;
/// The seconds between two recomputations of the summary of a live capture.
pub const SUMMARY_INTERVAL_SECONDS: f64 = 0.5;
/// The seconds between two refreshes of the live frame the tabs show.
pub const LIVE_FRAME_INTERVAL_SECONDS: f64 = 0.5;

/// A zone name in the merged zone tree with the indices of its child nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutNode {
    /// The interned name of the zone.
    pub name: u32,
    /// The child nodes in the order they were first seen.
    pub children: Vec<usize>,
}

/// A tree of zone names merged across calls and frames, so repeated zones share
/// one row. Node 0 is the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneLayout {
    /// The nodes; the first is the root.
    nodes: Vec<LayoutNode>,
}

impl Default for ZoneLayout {
    /// A layout holding only the root.
    fn default() -> Self {
        Self {
            nodes: vec![LayoutNode::default()],
        }
    }
}

impl ZoneLayout {
    /// The child of a node with a name, added when it does not exist.
    pub fn child(&mut self, parent: usize, name: u32) -> usize {
        let existing = self.nodes[parent]
            .children
            .iter()
            .copied()
            .find(|&candidate| self.nodes[candidate].name == name);
        if let Some(found) = existing {
            return found;
        }
        let created = self.nodes.len();
        self.nodes.push(LayoutNode {
            name,
            children: Vec::new(),
        });
        self.nodes[parent].children.push(created);
        created
    }

    /// Assigns each zone of a frame to a node, adding nodes as needed. A parent
    /// precedes its children; a zone without a valid parent sits under the root.
    pub fn place(&mut self, zones: &[Zone]) -> Vec<usize> {
        let mut placed = vec![0; zones.len()];
        for (index, zone) in zones.iter().enumerate() {
            let parent_node = valid_parent(zone, index).map_or(0, |parent| placed[parent]);
            placed[index] = self.child(parent_node, zone.name);
        }
        placed
    }

    /// A node by index.
    pub fn node(&self, index: usize) -> &LayoutNode {
        &self.nodes[index]
    }

    /// The number of nodes, the root included.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the layout holds only the root.
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    /// Resets the layout to only the root.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The index of the parent of the zone at `index`, when it has a valid one.
pub fn valid_parent(zone: &Zone, index: usize) -> Option<usize> {
    usize::try_from(zone.parent)
        .ok()
        .filter(|&parent| parent < index)
}

/// Accumulated time and call count of a layout node within one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeTiming {
    /// The time of all calls.
    pub total_ms: f64,
    /// The time of the children of all calls.
    pub child_ms: f64,
    /// The number of calls.
    pub calls: u32,
}

impl NodeTiming {
    /// The time not spent in children, never negative.
    pub fn self_ms(&self) -> f64 {
        (self.total_ms - self.child_ms).max(0.0)
    }
}

/// Adds the zones of a frame to the timing of their nodes.
pub fn time_zones(node_count: usize, zones: &[Zone], placed: &[usize]) -> Vec<NodeTiming> {
    let mut timings = vec![NodeTiming::default(); node_count];
    for (index, zone) in zones.iter().enumerate() {
        let timing = &mut timings[placed[index]];
        timing.total_ms += zone.duration_ms;
        timing.calls += 1;
        if let Some(parent) = valid_parent(zone, index) {
            timings[placed[parent]].child_ms += zone.duration_ms;
        }
    }
    timings
}

/// A row of a zone tree table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneRow {
    /// The layout node.
    pub node: usize,
    /// The nesting depth, 0 for the children of the root.
    pub depth: usize,
    /// Whether the node has children.
    pub has_children: bool,
    /// Whether the children are shown.
    pub open: bool,
}

/// Whether a node starts open: the top-level nodes that have children.
pub fn default_open(layout: &ZoneLayout, node: usize, parent: usize) -> bool {
    parent == 0 && !layout.node(node).children.is_empty()
}

/// The rows of a layout that are in sight, depth first. `toggled` holds the
/// nodes whose open state differs from [`default_open`].
pub fn zone_rows(layout: &ZoneLayout, toggled: &HashSet<usize>) -> Vec<ZoneRow> {
    let mut rows = Vec::new();
    push_rows(layout, toggled, 0, 0, &mut rows);
    rows
}

/// Appends the rows of the children of `parent` and of the open ones below.
fn push_rows(
    layout: &ZoneLayout,
    toggled: &HashSet<usize>,
    parent: usize,
    depth: usize,
    rows: &mut Vec<ZoneRow>,
) {
    for &node in &layout.node(parent).children {
        let has_children = !layout.node(node).children.is_empty();
        let open = has_children && default_open(layout, node, parent) != toggled.contains(&node);
        rows.push(ZoneRow {
            node,
            depth,
            has_children,
            open,
        });
        if open {
            push_rows(layout, toggled, node, depth + 1, rows);
        }
    }
}

/// Flips the open state of a node.
pub fn toggle_node(toggled: &mut HashSet<usize>, node: usize) {
    if !toggled.remove(&node) {
        toggled.insert(node);
    }
}

/// The frame with an index.
pub fn find_frame(capture: &Capture, index: u64) -> Option<&Frame> {
    capture.frames.iter().find(|frame| frame.index == index)
}

/// Which frame the detail tabs show: the pinned one, else a live frame that is
/// refreshed twice a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameChoice {
    /// The frame the user pinned.
    pub selected: Option<u64>,
    /// The live frame shown now.
    pub live: Option<u64>,
    /// The time the live frame was chosen.
    pub live_time: f64,
}

impl FrameChoice {
    /// The frame to show at time `now` in seconds. A pinned frame that is no
    /// longer in the capture is unpinned; the live frame moves to the newest
    /// when it is gone or older than the refresh interval.
    pub fn shown<'a>(&mut self, capture: &'a Capture, now: f64) -> Option<&'a Frame> {
        let newest = capture.frames.back()?;
        if let Some(selected) = self.selected {
            match find_frame(capture, selected) {
                Some(frame) => return Some(frame),
                None => self.selected = None,
            }
        }
        let current = self.live.and_then(|index| find_frame(capture, index));
        match current {
            Some(frame) if now - self.live_time < LIVE_FRAME_INTERVAL_SECONDS => Some(frame),
            _ => {
                self.live = Some(newest.index);
                self.live_time = now;
                Some(newest)
            }
        }
    }
}

/// The statistics of the capture and when they were computed.
#[derive(Clone, Debug, Default)]
pub struct SummaryCache {
    /// The revision of the feed the summary was computed for.
    revision: Option<u64>,
    /// The time it was computed.
    time: f64,
    /// The statistics.
    summary: Summary,
}

impl SummaryCache {
    /// Recomputes the statistics when the capture changed: at most twice a
    /// second while following, and not while a followed capture is paused.
    /// Returns whether it did.
    pub fn refresh(
        &mut self,
        capture: &Capture,
        revision: u64,
        following: bool,
        paused: bool,
        now: f64,
    ) -> bool {
        let stale = self.revision != Some(revision);
        let due =
            !following || self.revision.is_none() || now - self.time >= SUMMARY_INTERVAL_SECONDS;
        let frozen = paused && following && self.revision.is_some();
        if !stale || !due || frozen {
            return false;
        }
        self.summary = voxel_diagnostic::capture::summarize(capture, 0, 0);
        self.revision = Some(revision);
        self.time = now;
        true
    }

    /// The statistics.
    pub const fn summary(&self) -> &Summary {
        &self.summary
    }
}

/// The nesting depth of each zone, 0 for those without a valid parent.
pub fn zone_depths(zones: &[Zone]) -> Vec<usize> {
    let mut depths = vec![0; zones.len()];
    for (index, zone) in zones.iter().enumerate() {
        if let Some(parent) = valid_parent(zone, index) {
            depths[index] = depths[parent] + 1;
        }
    }
    depths
}

/// The row each zone is drawn in and how many rows there are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lanes {
    /// The row of each zone.
    pub rows: Vec<usize>,
    /// The number of rows.
    pub count: usize,
}

/// Packs the zones into rows: a root zone takes the first lane whose zones have
/// ended, and its descendants sit below it in that lane, so zones that overlap
/// in time never share a row.
pub fn pack_lanes(zones: &[Zone]) -> Lanes {
    let depths = zone_depths(zones);
    let mut root_of = vec![0; zones.len()];
    for (index, zone) in zones.iter().enumerate() {
        root_of[index] = valid_parent(zone, index).map_or(index, |parent| root_of[parent]);
    }
    let mut roots: Vec<usize> = (0..zones.len())
        .filter(|&index| root_of[index] == index)
        .collect();
    roots.sort_by(|&a, &b| zones[a].begin_ms.total_cmp(&zones[b].begin_ms));
    let mut lane_ends: Vec<f64> = Vec::new();
    let mut lane_of_root = vec![0; zones.len()];
    for root in roots {
        let zone = &zones[root];
        let lane = lane_ends.iter().position(|&end| end <= zone.begin_ms);
        let lane = lane.unwrap_or_else(|| {
            lane_ends.push(0.0);
            lane_ends.len() - 1
        });
        lane_ends[lane] = zone.begin_ms + zone.duration_ms;
        lane_of_root[root] = lane;
    }
    let mut heights = vec![1; lane_ends.len()];
    for index in 0..zones.len() {
        let lane = lane_of_root[root_of[index]];
        heights[lane] = heights[lane].max(depths[index] + 1);
    }
    let mut bases = Vec::with_capacity(heights.len());
    let mut count = 0;
    for height in &heights {
        bases.push(count);
        count += height;
    }
    let rows = (0..zones.len())
        .map(|index| bases[lane_of_root[root_of[index]]] + depths[index])
        .collect();
    Lanes { rows, count }
}

/// A zone as a bar of the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// The index of the zone.
    pub zone: usize,
    /// The left edge in pixels from the left of the chart.
    pub x0: f32,
    /// The right edge, at least a pixel from the left one.
    pub x1: f32,
    /// The row.
    pub row: usize,
}

/// The bars of zones scaled so `span_ms` fills `width`, relative to the earliest
/// zone, and the number of rows. Empty when there are no zones or no span.
pub fn flame_bars(zones: &[Zone], span_ms: f64, width: f32) -> (Vec<Bar>, usize) {
    if zones.is_empty() || span_ms <= 0.0 {
        return (Vec::new(), 0);
    }
    let lanes = pack_lanes(zones);
    let origin_ms = zones
        .iter()
        .map(|zone| zone.begin_ms)
        .fold(f64::INFINITY, f64::min);
    let pixels_per_ms = f64::from(width) / span_ms;
    let bars = zones
        .iter()
        .enumerate()
        .map(|(zone, entry)| {
            let x0 = ((entry.begin_ms - origin_ms) * pixels_per_ms) as f32;
            let x1 = (x0 + 1.0).max(x0 + (entry.duration_ms * pixels_per_ms) as f32);
            Bar {
                zone,
                x0,
                x1,
                row: lanes.rows[zone],
            }
        })
        .collect();
    (bars, lanes.count)
}

/// The hue, from 0 to 1, a zone name is drawn in: a stable hash of the name.
pub fn zone_hue(name: &str) -> f32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 360) as f32 / 360.0
}

/// How a frame compares to the budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameBand {
    /// Within 60 frames per second.
    Fast,
    /// Slower than 60 but within 30 frames per second.
    OverBudget,
    /// Slower than 30 frames per second.
    Slow,
}

/// The band of a frame duration.
pub fn frame_band(milliseconds: f64) -> FrameBand {
    if milliseconds > SLOW_FRAME_MS {
        FrameBand::Slow
    } else if milliseconds > FRAME_BUDGET_MS {
        FrameBand::OverBudget
    } else {
        FrameBand::Fast
    }
}

/// The duration the full height of the graph stands for.
pub fn graph_scale_ms(p99_ms: f64) -> f64 {
    (SLOW_FRAME_MS * 1.1).max(p99_ms * 1.25)
}

/// The distance from the top of a graph of `height` to the line of a duration;
/// durations beyond the scale are clamped to the top.
pub fn graph_y(milliseconds: f64, scale_ms: f64, height: f32) -> f32 {
    let clamped = milliseconds.min(scale_ms);
    height - (clamped / scale_ms) as f32 * height
}

/// The frames the graph shows when it is `width` pixels wide: the newest ones
/// that fit.
pub fn visible_frames(total: usize, width: f32) -> Range<usize> {
    let fit = (width / BAR_WIDTH).max(1.0) as usize;
    total.saturating_sub(fit)..total
}

/// The frame under a horizontal offset from the left of the graph, as an index
/// into the capture.
pub fn frame_at(offset: f32, range: &Range<usize>) -> Option<usize> {
    if offset < 0.0 {
        return None;
    }
    let slot = (offset / BAR_WIDTH) as usize;
    (slot < range.len()).then(|| range.start + slot)
}

/// Frames per second for a frame duration, 0 for a non-positive one.
pub fn frames_per_second(milliseconds: f64) -> f64 {
    if milliseconds > 0.0 {
        1000.0 / milliseconds
    } else {
        0.0
    }
}

/// The three statements of the distribution line: frame rate and 1% low, the
/// frame time percentiles and the GPU time percentiles.
pub fn distribution_line(frame: &Distribution, gpu: &Distribution) -> [String; 3] {
    [
        format!(
            "FPS {:.0}  1% low {:.0}",
            frames_per_second(frame.mean_ms),
            frames_per_second(frame.p99_ms)
        ),
        format!(
            "Frame  mean {:.2}  p50 {:.2}  p95 {:.2}  p99 {:.2}  max {:.2} ms",
            frame.mean_ms, frame.p50_ms, frame.p95_ms, frame.p99_ms, frame.max_ms
        ),
        format!(
            "GPU  mean {:.2}  p95 {:.2}  p99 {:.2}  max {:.2} ms",
            gpu.mean_ms, gpu.p95_ms, gpu.p99_ms, gpu.max_ms
        ),
    ]
}

/// The text of the tooltip of a frame of the graph.
pub fn frame_tooltip(frame: &Frame) -> String {
    graph_tooltip(frame.index, frame.duration_ms, frame.gpu_ms())
}

/// The tooltip text for a frame number and its CPU and GPU times.
pub fn graph_tooltip(index: u64, cpu_ms: f64, gpu_ms: f64) -> String {
    format!("Frame {index}\nCPU {cpu_ms:.2} ms\nGPU {gpu_ms:.2} ms")
}

/// The heading of a track.
pub const fn track_label(track: Track) -> &'static str {
    match track {
        Track::Cpu => "CPU",
        Track::Gpu => "GPU",
        Track::Worker => "Other threads",
    }
}

/// Whether text passes a filter: comma separated terms, any of which may match
/// case-insensitively; a term led by `-` excludes. An empty filter passes all.
pub fn matches_filter(filter: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    let mut included = false;
    let mut any_include = false;
    for term in filter.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        match term.strip_prefix('-') {
            Some(excluded) => {
                if !excluded.is_empty() && text.contains(&excluded.to_lowercase()) {
                    return false;
                }
            }
            None => {
                any_include = true;
                included |= text.contains(&term.to_lowercase());
            }
        }
    }
    included || !any_include
}

/// A row of the summary table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummaryRow {
    /// The heading of a track.
    Track(Track),
    /// The statistic at an index of the summary.
    Zone(usize),
}

/// The rows of the summary that pass the filter, a heading before the first
/// zone of each track.
pub fn summary_rows(zones: &[Statistic], filter: &str) -> Vec<SummaryRow> {
    let mut rows = Vec::new();
    let mut track = None;
    for (index, statistic) in zones.iter().enumerate() {
        if !matches_filter(filter, &statistic.path) {
            continue;
        }
        if track != Some(statistic.track) {
            track = Some(statistic.track);
            rows.push(SummaryRow::Track(statistic.track));
        }
        rows.push(SummaryRow::Zone(index));
    }
    rows
}

/// The part of a counter name before the first slash, `other` without one.
pub fn counter_group(name: &str) -> &str {
    name.split_once('/').map_or("other", |(group, _)| group)
}

/// The part of a counter name after the first slash, the whole name without one.
pub fn counter_label(name: &str) -> &str {
    name.split_once('/').map_or(name, |(_, label)| label)
}

/// The runs of counters that share a group, in order.
pub fn group_counters(counters: &[CounterStatistic]) -> Vec<(String, Range<usize>)> {
    let mut groups: Vec<(String, Range<usize>)> = Vec::new();
    for (index, counter) in counters.iter().enumerate() {
        let group = counter_group(&counter.name);
        match groups.last_mut() {
            Some((name, range)) if name == group => range.end = index + 1,
            _ => groups.push((group.to_owned(), index..index + 1)),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zone.
    fn zone(name: u32, parent: i32, begin_ms: f64, duration_ms: f64) -> Zone {
        Zone {
            name,
            parent,
            begin_ms,
            duration_ms,
        }
    }

    /// A frame with an index and a duration.
    fn frame(index: u64, duration_ms: f64) -> Frame {
        Frame {
            index,
            duration_ms,
            ..Frame::default()
        }
    }

    /// A capture of frames with the given indices.
    fn capture(indices: &[u64]) -> Capture {
        Capture {
            frames: indices.iter().map(|&index| frame(index, 5.0)).collect(),
            ..Capture::default()
        }
    }

    /// Repeated zones of a name under the same parent share a node.
    #[test]
    fn layout_merges_repeated_zones() {
        let mut layout = ZoneLayout::default();
        let zones = [
            zone(1, -1, 0.0, 10.0),
            zone(2, 0, 0.0, 4.0),
            zone(2, 0, 4.0, 3.0),
            zone(3, 0, 7.0, 1.0),
        ];
        let placed = layout.place(&zones);
        assert_eq!(placed[1], placed[2]);
        assert_ne!(placed[1], placed[3]);
        assert_eq!(layout.len(), 4);
        assert_eq!(layout.node(placed[0]).children.len(), 2);
        let again = layout.place(&zones);
        assert_eq!(again, placed);
        assert_eq!(layout.len(), 4);
        layout.clear();
        assert!(layout.is_empty());
    }

    /// A parent that does not precede its zone puts the zone under the root.
    #[test]
    fn invalid_parents_sit_under_the_root() {
        let mut layout = ZoneLayout::default();
        let placed = layout.place(&[zone(1, 5, 0.0, 1.0), zone(2, 1, 0.0, 1.0)]);
        assert_eq!(layout.node(0).children.len(), 2);
        assert_eq!(placed[0], layout.node(0).children[0]);
        assert_eq!(
            zone_depths(&[zone(1, 5, 0.0, 1.0), zone(2, 1, 0.0, 1.0)]),
            [0, 0]
        );
    }

    /// Timings add calls, totals and child time per node.
    #[test]
    fn timings_split_total_and_self() {
        let mut layout = ZoneLayout::default();
        let zones = [
            zone(1, -1, 0.0, 10.0),
            zone(2, 0, 0.0, 4.0),
            zone(2, 0, 4.0, 3.0),
        ];
        let placed = layout.place(&zones);
        let timings = time_zones(layout.len(), &zones, &placed);
        let root = timings[placed[0]];
        assert_eq!(root.calls, 1);
        assert!((root.total_ms - 10.0).abs() < 1e-9);
        assert!((root.child_ms - 7.0).abs() < 1e-9);
        assert!((root.self_ms() - 3.0).abs() < 1e-9);
        let child = timings[placed[1]];
        assert_eq!(child.calls, 2);
        assert!((child.total_ms - 7.0).abs() < 1e-9);
        let overshoot = NodeTiming {
            total_ms: 1.0,
            child_ms: 2.0,
            calls: 1,
        };
        assert_eq!(overshoot.self_ms(), 0.0);
    }

    /// Top-level nodes with children start open and toggling flips them.
    #[test]
    fn rows_follow_the_open_state() {
        let mut layout = ZoneLayout::default();
        let zones = [
            zone(1, -1, 0.0, 10.0),
            zone(2, 0, 0.0, 4.0),
            zone(3, 1, 0.0, 1.0),
            zone(4, -1, 10.0, 1.0),
        ];
        let placed = layout.place(&zones);
        let mut toggled = HashSet::new();
        let rows = zone_rows(&layout, &toggled);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].depth, 0);
        assert!(rows[0].open && rows[0].has_children);
        assert!(!rows[1].open && rows[1].has_children);
        assert_eq!(rows[2].node, placed[3]);
        toggle_node(&mut toggled, placed[1]);
        assert_eq!(zone_rows(&layout, &toggled).len(), 4);
        toggle_node(&mut toggled, placed[0]);
        assert_eq!(zone_rows(&layout, &toggled).len(), 2);
        toggle_node(&mut toggled, placed[0]);
        toggle_node(&mut toggled, placed[1]);
        assert_eq!(zone_rows(&layout, &toggled).len(), 3);
    }

    /// Frames are found by their index, not their position.
    #[test]
    fn finds_frames_by_index() {
        let capture = capture(&[10, 11, 14]);
        assert_eq!(find_frame(&capture, 14).map(|frame| frame.index), Some(14));
        assert!(find_frame(&capture, 12).is_none());
    }

    /// A pinned frame wins, a missing one is unpinned and the live frame moves
    /// only after the interval.
    #[test]
    fn chooses_the_shown_frame() {
        let mut capture = capture(&[1, 2, 3]);
        let mut choice = FrameChoice::default();
        assert_eq!(choice.shown(&capture, 0.0).map(|f| f.index), Some(3));
        capture.frames.push_back(frame(4, 5.0));
        assert_eq!(choice.shown(&capture, 0.2).map(|f| f.index), Some(3));
        assert_eq!(choice.shown(&capture, 0.6).map(|f| f.index), Some(4));
        choice.selected = Some(2);
        assert_eq!(choice.shown(&capture, 0.7).map(|f| f.index), Some(2));
        capture.frames.pop_front();
        capture.frames.pop_front();
        assert_eq!(choice.shown(&capture, 0.8).map(|f| f.index), Some(4));
        assert_eq!(choice.selected, None);
        assert!(choice.shown(&Capture::default(), 0.9).is_none());
    }

    /// A summary is recomputed when stale, rate limited while following and
    /// frozen while paused.
    #[test]
    fn summary_refresh_rules() {
        let mut capture = capture(&[1, 2, 3]);
        let mut cache = SummaryCache::default();
        assert!(cache.refresh(&capture, 1, true, false, 0.0));
        assert_eq!(cache.summary().frames, 3);
        assert!(!cache.refresh(&capture, 1, true, false, 5.0));
        capture.frames.push_back(frame(4, 5.0));
        assert!(!cache.refresh(&capture, 2, true, false, 0.2));
        assert!(!cache.refresh(&capture, 2, true, true, 5.0));
        assert_eq!(cache.summary().frames, 3);
        assert!(cache.refresh(&capture, 2, true, false, 0.6));
        assert_eq!(cache.summary().frames, 4);
        assert!(cache.refresh(&capture, 3, false, true, 0.7));
    }

    /// Depth counts the valid parents above a zone.
    #[test]
    fn depths_follow_parents() {
        let zones = [
            zone(1, -1, 0.0, 10.0),
            zone(2, 0, 0.0, 4.0),
            zone(3, 1, 0.0, 1.0),
            zone(4, 0, 5.0, 1.0),
        ];
        assert_eq!(zone_depths(&zones), [0, 1, 2, 1]);
    }

    /// Roots that overlap take separate lanes below each other's descendants.
    #[test]
    fn lanes_separate_overlapping_roots() {
        let zones = [
            zone(1, -1, 0.0, 5.0),
            zone(2, 0, 0.0, 2.0),
            zone(3, -1, 1.0, 5.0),
            zone(4, -1, 5.0, 1.0),
        ];
        let lanes = pack_lanes(&zones);
        assert_eq!(lanes.rows, [0, 1, 2, 0]);
        assert_eq!(lanes.count, 3);
        assert_eq!(pack_lanes(&[]), Lanes::default());
        let sequential = pack_lanes(&[zone(1, -1, 0.0, 1.0), zone(2, -1, 1.0, 1.0)]);
        assert_eq!(sequential.rows, [0, 0]);
        assert_eq!(sequential.count, 1);
    }

    /// Bars scale to the span and never vanish.
    #[test]
    fn bars_scale_to_the_span() {
        let zones = [zone(1, -1, 2.0, 10.0), zone(2, 0, 2.0, 0.0001)];
        let (bars, rows) = flame_bars(&zones, 10.0, 200.0);
        assert_eq!(rows, 2);
        assert_eq!(bars[0].x0, 0.0);
        assert!((bars[0].x1 - 200.0).abs() < 1e-3);
        assert!((bars[1].x1 - bars[1].x0 - 1.0).abs() < 1e-3);
        assert_eq!(bars[1].row, 1);
        assert!(flame_bars(&zones, 0.0, 200.0).0.is_empty());
        assert!(flame_bars(&[], 10.0, 200.0).0.is_empty());
    }

    /// The hue of a name is stable and inside the range.
    #[test]
    fn hues_are_stable() {
        assert_eq!(zone_hue("render"), zone_hue("render"));
        assert_ne!(zone_hue("render"), zone_hue("physics"));
        assert!((0.0..1.0).contains(&zone_hue("anything")));
    }

    /// Frame bands split at the 60 and 30 frames per second budgets.
    #[test]
    fn bands_follow_budgets() {
        assert_eq!(frame_band(10.0), FrameBand::Fast);
        assert_eq!(frame_band(20.0), FrameBand::OverBudget);
        assert_eq!(frame_band(40.0), FrameBand::Slow);
    }

    /// The graph scale leaves room above the slow budget and clamps heights.
    #[test]
    fn graph_geometry() {
        assert!((graph_scale_ms(5.0) - SLOW_FRAME_MS * 1.1).abs() < 1e-9);
        assert!((graph_scale_ms(100.0) - 125.0).abs() < 1e-9);
        assert_eq!(graph_y(0.0, 40.0, 96.0), 96.0);
        assert_eq!(graph_y(1000.0, 40.0, 96.0), 0.0);
        assert!((graph_y(20.0, 40.0, 96.0) - 48.0).abs() < 1e-4);
        assert_eq!(visible_frames(1000, 30.0), 990..1000);
        assert_eq!(visible_frames(4, 300.0), 0..4);
        assert_eq!(visible_frames(4, 0.0), 3..4);
    }

    /// A pointer offset maps to the frame whose bar it is over.
    #[test]
    fn frame_hit_testing() {
        let range = 90..100;
        assert_eq!(frame_at(0.0, &range), Some(90));
        assert_eq!(frame_at(2.9, &range), Some(90));
        assert_eq!(frame_at(3.0, &range), Some(91));
        assert_eq!(frame_at(29.9, &range), Some(99));
        assert_eq!(frame_at(30.0, &range), None);
        assert_eq!(frame_at(-1.0, &range), None);
    }

    /// Rates, the 1% low and the percentile lines are formatted.
    #[test]
    fn distribution_statements() {
        assert_eq!(frames_per_second(0.0), 0.0);
        assert!((frames_per_second(8.0) - 125.0).abs() < 1e-9);
        let cpu = Distribution {
            mean_ms: 10.0,
            stddev_ms: 0.0,
            p50_ms: 9.0,
            p95_ms: 12.0,
            p99_ms: 20.0,
            max_ms: 25.0,
        };
        let [rate, frame, gpu] = distribution_line(&cpu, &Distribution::default());
        assert_eq!(rate, "FPS 100  1% low 50");
        assert_eq!(
            frame,
            "Frame  mean 10.00  p50 9.00  p95 12.00  p99 20.00  max 25.00 ms"
        );
        assert_eq!(gpu, "GPU  mean 0.00  p95 0.00  p99 0.00  max 0.00 ms");
    }

    /// The tooltip of a frame lists both times.
    #[test]
    fn frame_tooltip_lists_times() {
        let mut shown = frame(7, 16.666);
        shown.gpu = vec![zone(1, -1, 0.0, 3.0)];
        assert_eq!(frame_tooltip(&shown), "Frame 7\nCPU 16.67 ms\nGPU 3.00 ms");
    }

    /// Filters include, exclude and ignore case.
    #[test]
    fn filter_terms() {
        assert!(matches_filter("", "anything"));
        assert!(matches_filter("render", "Frame/Render/Pass"));
        assert!(!matches_filter("physics", "Frame/Render/Pass"));
        assert!(matches_filter("physics, render", "Frame/Render/Pass"));
        assert!(!matches_filter("-render", "Frame/Render/Pass"));
        assert!(matches_filter("frame,-physics", "Frame/Render/Pass"));
        assert!(!matches_filter("frame,-pass", "Frame/Render/Pass"));
        assert!(matches_filter("-physics", "Frame/Render/Pass"));
    }

    /// A statistic for a path on a track.
    fn statistic(path: &str, track: Track) -> Statistic {
        Statistic {
            path: path.to_owned(),
            name: path.rsplit('/').next().unwrap_or(path).to_owned(),
            track,
            depth: path.matches('/').count(),
            calls: 1.0,
            mean_ms: 1.0,
            self_ms: 1.0,
            stddev_ms: 0.0,
            p50_ms: 1.0,
            p95_ms: 1.0,
            p99_ms: 1.0,
            max_ms: 1.0,
        }
    }

    /// Track headings precede the first row of each track and filtering skips
    /// tracks with no match.
    #[test]
    fn summary_rows_group_by_track() {
        let zones = [
            statistic("Frame", Track::Cpu),
            statistic("Frame/Update", Track::Cpu),
            statistic("Pass", Track::Gpu),
        ];
        let rows = summary_rows(&zones, "");
        assert_eq!(
            rows,
            [
                SummaryRow::Track(Track::Cpu),
                SummaryRow::Zone(0),
                SummaryRow::Zone(1),
                SummaryRow::Track(Track::Gpu),
                SummaryRow::Zone(2),
            ]
        );
        assert_eq!(
            summary_rows(&zones, "pass"),
            [SummaryRow::Track(Track::Gpu), SummaryRow::Zone(2)]
        );
        assert_eq!(track_label(Track::Worker), "Other threads");
    }

    /// A counter statistic.
    fn counter(name: &str) -> CounterStatistic {
        CounterStatistic {
            name: name.to_owned(),
            mean: 1.0,
            min: 0.0,
            max: 2.0,
            last: 1.0,
        }
    }

    /// Counter names split at the first slash and group in runs.
    #[test]
    fn counters_group_by_prefix() {
        assert_eq!(counter_group("render/draws"), "render");
        assert_eq!(counter_label("render/draws/total"), "draws/total");
        assert_eq!(counter_group("plain"), "other");
        assert_eq!(counter_label("plain"), "plain");
        let counters = [
            counter("physics/bodies"),
            counter("render/draws"),
            counter("render/tris"),
            counter("plain"),
        ];
        let groups = group_counters(&counters);
        assert_eq!(
            groups,
            [
                ("physics".to_owned(), 0..1),
                ("render".to_owned(), 1..3),
                ("other".to_owned(), 3..4),
            ]
        );
        assert!(group_counters(&[]).is_empty());
    }
}
