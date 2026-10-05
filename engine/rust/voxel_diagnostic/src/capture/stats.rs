//! Timing statistics over a range of capture frames.

use std::collections::HashMap;

use crate::model::{Capture, Track, Zone};

/// Mean, spread and percentiles of a set of durations.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Distribution {
    /// Arithmetic mean.
    pub mean_ms: f64,
    /// Sample standard deviation.
    pub stddev_ms: f64,
    /// Median.
    pub p50_ms: f64,
    /// 95th percentile.
    pub p95_ms: f64,
    /// 99th percentile.
    pub p99_ms: f64,
    /// Largest sample.
    pub max_ms: f64,
}

/// Timing statistics for one zone path on one track.
#[derive(Clone, Debug, PartialEq)]
pub struct Statistic {
    /// Names from the root to the zone, joined by `/`.
    pub path: String,
    /// The zone's own name.
    pub name: String,
    /// The track the zone is on.
    pub track: Track,
    /// Nesting depth, 0 for a root.
    pub depth: usize,
    /// Mean calls per frame.
    pub calls: f64,
    /// Mean total time per frame.
    pub mean_ms: f64,
    /// Mean time per frame excluding children.
    pub self_ms: f64,
    /// Standard deviation of the total time.
    pub stddev_ms: f64,
    /// Median total time.
    pub p50_ms: f64,
    /// 95th percentile total time.
    pub p95_ms: f64,
    /// 99th percentile total time.
    pub p99_ms: f64,
    /// Largest total time.
    pub max_ms: f64,
}

/// Statistics of one counter across frames.
#[derive(Clone, Debug, PartialEq)]
pub struct CounterStatistic {
    /// Counter name.
    pub name: String,
    /// Mean value.
    pub mean: f64,
    /// Smallest value.
    pub min: f64,
    /// Largest value.
    pub max: f64,
    /// Value in the last frame that sampled it.
    pub last: f64,
}

/// Aggregated statistics of a range of capture frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Frames included.
    pub frames: usize,
    /// Frame time distribution.
    pub frame: Distribution,
    /// GPU time distribution.
    pub gpu: Distribution,
    /// Zone paths in depth-first order.
    pub zones: Vec<Statistic>,
    /// Counters sorted by name.
    pub counters: Vec<CounterStatistic>,
}

/// Picks a quantile by nearest rank.
fn nearest_rank(sorted: &[f64], quantile: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let last = (sorted.len() - 1) as f64;
    let rank = (quantile * last).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

/// Summarises samples as mean, deviation, percentiles and maximum.
fn distribution(mut values: Vec<f64>) -> Distribution {
    if values.is_empty() {
        return Distribution::default();
    }
    values.sort_by(f64::total_cmp);
    let total: f64 = values.iter().sum();
    let mean_ms = total / values.len() as f64;
    let stddev_ms = if values.len() > 1 {
        let squares: f64 = values
            .iter()
            .map(|value| (value - mean_ms) * (value - mean_ms))
            .sum();
        (squares / (values.len() - 1) as f64).sqrt()
    } else {
        0.0
    };
    Distribution {
        mean_ms,
        stddev_ms,
        p50_ms: nearest_rank(&values, 0.50),
        p95_ms: nearest_rank(&values, 0.95),
        p99_ms: nearest_rank(&values, 0.99),
        max_ms: values.last().copied().unwrap_or(0.0),
    }
}

/// Per-frame totals for one zone path in the call tree.
struct PathAccumulator {
    /// Zone name id.
    name: u32,
    /// Parent path index, or -1 for a root.
    parent: i64,
    /// The track of the path.
    track: Track,
    /// Nesting depth.
    depth: usize,
    /// Total time per frame.
    total: Vec<f64>,
    /// Self time per frame.
    own: Vec<f64>,
    /// Calls over all frames.
    calls: f64,
    /// Child path indices.
    children: Vec<usize>,
}

/// The call-tree paths seen across a range of frames and their timings.
struct PathTable {
    /// Frames the per-path series are sized for.
    frames: usize,
    /// Every path.
    paths: Vec<PathAccumulator>,
    /// Root path indices.
    roots: Vec<usize>,
    /// Path of each zone of the frame being accumulated.
    resolved: Vec<usize>,
    /// Path index by parent, track and name.
    lookup: HashMap<u64, usize>,
}

impl PathTable {
    /// Creates an empty table for `frames` frames.
    fn new(frames: usize) -> Self {
        Self {
            frames,
            paths: Vec::new(),
            roots: Vec::new(),
            resolved: Vec::new(),
            lookup: HashMap::new(),
        }
    }

    /// Finds or creates the path for a zone under a parent path.
    fn resolve(&mut self, track: Track, parent: i64, name: u32) -> usize {
        let key = (((parent + 1) as u64) << 33) | ((track as u64) << 32) | u64::from(name);
        if let Some(&found) = self.lookup.get(&key) {
            return found;
        }
        let index = self.paths.len();
        let depth = usize::try_from(parent)
            .ok()
            .and_then(|parent| self.paths.get(parent))
            .map_or(0, |parent| parent.depth + 1);
        self.paths.push(PathAccumulator {
            name,
            parent,
            track,
            depth,
            total: vec![0.0; self.frames],
            own: vec![0.0; self.frames],
            calls: 0.0,
            children: Vec::new(),
        });
        match usize::try_from(parent)
            .ok()
            .and_then(|parent| self.paths.get_mut(parent))
        {
            Some(parent) => parent.children.push(index),
            None => self.roots.push(index),
        }
        self.lookup.insert(key, index);
        index
    }

    /// Adds one frame's zones to their paths; parents must precede children.
    fn accumulate(&mut self, track: Track, zones: &[Zone], frame: usize) {
        self.resolved.clear();
        self.resolved.resize(zones.len(), 0);
        for (index, zone) in zones.iter().enumerate() {
            let parent_zone = usize::try_from(zone.parent)
                .ok()
                .filter(|&parent| parent < index);
            let parent_path = parent_zone.map_or(-1, |parent| self.resolved[parent] as i64);
            let path = self.resolve(track, parent_path, zone.name);
            self.resolved[index] = path;
            let entry = &mut self.paths[path];
            entry.total[frame] += zone.duration_ms;
            entry.own[frame] += zone.duration_ms;
            entry.calls += 1.0;
            if let Ok(parent) = usize::try_from(parent_path) {
                self.paths[parent].own[frame] -= zone.duration_ms;
            }
        }
    }

    /// Averages a path's total time over its frames.
    fn mean(&self, index: usize) -> f64 {
        let total = &self.paths[index].total;
        if total.is_empty() {
            0.0
        } else {
            total.iter().sum::<f64>() / total.len() as f64
        }
    }

    /// Computes statistics for every path in depth-first order, tracks first
    /// and heavier paths first.
    fn statistics(&self, capture: &Capture) -> Vec<Statistic> {
        let mut output: Vec<Option<Statistic>> = Vec::with_capacity(self.paths.len());
        let mut paths: Vec<String> = Vec::with_capacity(self.paths.len());
        for entry in &self.paths {
            let name = capture.name(entry.name).to_owned();
            let path = match usize::try_from(entry.parent)
                .ok()
                .and_then(|parent| paths.get(parent))
            {
                Some(parent) => format!("{parent}/{name}"),
                None => name.clone(),
            };
            let totals = distribution(entry.total.clone());
            let selves = distribution(entry.own.clone());
            output.push(Some(Statistic {
                path: path.clone(),
                name,
                track: entry.track,
                depth: entry.depth,
                calls: if self.frames == 0 {
                    0.0
                } else {
                    entry.calls / self.frames as f64
                },
                mean_ms: totals.mean_ms,
                self_ms: selves.mean_ms,
                stddev_ms: totals.stddev_ms,
                p50_ms: totals.p50_ms,
                p95_ms: totals.p95_ms,
                p99_ms: totals.p99_ms,
                max_ms: totals.max_ms,
            }));
            paths.push(path);
        }
        let means: Vec<f64> = (0..self.paths.len())
            .map(|index| self.mean(index))
            .collect();
        let tracks: Vec<Track> = self.paths.iter().map(|path| path.track).collect();
        let mut pending = self.roots.clone();
        pending.sort_by(|&a, &b| {
            tracks[a]
                .cmp(&tracks[b])
                .then(means[b].total_cmp(&means[a]))
        });
        pending.reverse();
        let mut ordered = Vec::with_capacity(output.len());
        while let Some(index) = pending.pop() {
            if let Some(statistic) = output[index].take() {
                ordered.push(statistic);
            }
            let mut children = self.paths[index].children.clone();
            children.sort_by(|&a, &b| means[b].total_cmp(&means[a]));
            pending.extend(children.into_iter().rev());
        }
        ordered
    }
}

/// Aggregates counters over the selected frames: mean, minimum, maximum and
/// last value per counter, sorted by name.
fn counter_statistics(capture: &Capture, selected: &[usize]) -> Vec<CounterStatistic> {
    /// Running totals of one counter.
    struct Accumulator {
        /// Sum of the samples.
        sum: f64,
        /// Smallest sample.
        min: f64,
        /// Largest sample.
        max: f64,
        /// Most recent sample.
        last: f64,
        /// Number of samples.
        samples: usize,
    }
    let mut order: Vec<u32> = Vec::new();
    let mut accumulators: HashMap<u32, Accumulator> = HashMap::new();
    for &index in selected {
        for counter in &capture.frames[index].counters {
            let entry = accumulators.entry(counter.name).or_insert_with(|| {
                order.push(counter.name);
                Accumulator {
                    sum: 0.0,
                    min: f64::MAX,
                    max: f64::MIN,
                    last: 0.0,
                    samples: 0,
                }
            });
            entry.sum += counter.value;
            entry.min = entry.min.min(counter.value);
            entry.max = entry.max.max(counter.value);
            entry.last = counter.value;
            entry.samples += 1;
        }
    }
    let mut output: Vec<CounterStatistic> = order
        .iter()
        .filter_map(|name| {
            let entry = accumulators.get(name)?;
            Some(CounterStatistic {
                name: capture.name(*name).to_owned(),
                mean: entry.sum / entry.samples as f64,
                min: entry.min,
                max: entry.max,
                last: entry.last,
            })
        })
        .collect();
    output.sort_by(|a, b| a.name.cmp(&b.name));
    output
}

/// Aggregates frames from `first`, skipping warmup frames; `count` frames, or
/// all remaining when it is 0.
pub fn summarize(capture: &Capture, first: usize, count: usize) -> Summary {
    let begin = first.min(capture.frames.len());
    let end = if count == 0 {
        capture.frames.len()
    } else {
        capture.frames.len().min(begin + count)
    };
    let selected: Vec<usize> = (begin..end)
        .filter(|&index| !capture.frames[index].warmup)
        .collect();
    let mut table = PathTable::new(selected.len());
    let mut frame_ms = Vec::with_capacity(selected.len());
    let mut gpu_ms = Vec::new();
    for (slot, &index) in selected.iter().enumerate() {
        let frame = &capture.frames[index];
        frame_ms.push(frame.duration_ms);
        if !frame.gpu.is_empty() {
            gpu_ms.push(frame.gpu_ms());
        }
        table.accumulate(Track::Cpu, &frame.cpu, slot);
        table.accumulate(Track::Gpu, &frame.gpu, slot);
        table.accumulate(Track::Worker, &frame.workers, slot);
    }
    Summary {
        frames: selected.len(),
        frame: distribution(frame_ms),
        gpu: distribution(gpu_ms),
        zones: table.statistics(capture),
        counters: counter_statistics(capture, &selected),
    }
}
