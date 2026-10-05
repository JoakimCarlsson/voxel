//! The `profile` commands: recording a capture and reading it back as
//! summaries, counters, comparisons and traces.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use voxel_diagnostic::capture::{Distribution, Reader, Statistic, Summary, summarize, trace_json};
use voxel_diagnostic::{Capture, Track, Zone};

use super::launch::profile_capture;
use super::numbers::{stod, stoull};
use crate::command::paths::{generic, lexically_normal};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, choice_option, dry_run, flag_option, required,
    value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, failed, fields, rows, uncaught};

/// Scales a duration to thousandths for rounding.
const DISPLAY_SCALE: f64 = 1000.0;
/// Converts a ratio to percent.
const PERCENT: f64 = 100.0;
/// Milliseconds in a second.
const MILLISECONDS_PER_SECOND: f64 = 1000.0;

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    let skip = |description: &str| value_option("skip", ArgumentType::Integer, description);
    let capture = || required("capture", ArgumentType::Path, "A .vprof capture");
    vec![
        CommandSpec::new(
            "profile",
            "capture",
            "Run the game and record a frame profile of every zone",
            profile_capture,
        )
        .streaming()
        .reporting_schema()
        .with_arguments(vec![required(
            "output",
            ArgumentType::Path,
            "Where to write the .vprof capture",
        )])
        .with_options(vec![
            value_option("scene", ArgumentType::Path, "The scene to profile"),
            value_option(
                "frames",
                ArgumentType::Integer,
                "Frames to record, 600 by default",
            ),
            value_option(
                "warmup",
                ArgumentType::Integer,
                "Frames to run before recording, 60 by default",
            ),
            value_option("width", ArgumentType::Integer, "Pixels across"),
            value_option("height", ArgumentType::Integer, "Pixels down"),
            flag_option("window", "Run in a window instead of headless"),
        ]),
        CommandSpec::new(
            "profile",
            "summary",
            "Per-zone cost of a capture: mean, self and percentiles",
            profile_summary,
        )
        .without_project()
        .reporting_schema()
        .with_arguments(vec![capture()])
        .with_options(vec![
            skip("Frames to leave out at the start"),
            choice_option(
                "track",
                "Which zones to list",
                &["all", "cpu", "gpu", "worker"],
            ),
            choice_option(
                "sort",
                "Tree order, or heaviest first by a figure",
                &["tree", "mean", "self", "p95", "p99", "max"],
            ),
            value_option("top", ArgumentType::Integer, "List only this many zones"),
        ]),
        CommandSpec::new(
            "profile",
            "startup",
            "What startup, the first frame and warm-up cost",
            profile_startup,
        )
        .without_project()
        .reporting_schema()
        .with_arguments(vec![capture()]),
        CommandSpec::new(
            "profile",
            "counters",
            "The counters a capture recorded, with mean, min and max",
            profile_counters,
        )
        .without_project()
        .reporting_schema()
        .with_arguments(vec![capture()])
        .with_options(vec![skip("Frames to leave out at the start")]),
        CommandSpec::new(
            "profile",
            "compare",
            "What got slower or faster between two captures",
            profile_compare,
        )
        .without_project()
        .reporting_schema()
        .with_arguments(vec![
            required("base", ArgumentType::Path, "The capture to compare against"),
            required("other", ArgumentType::Path, "The capture being judged"),
        ])
        .with_options(vec![
            skip("Frames to leave out at the start of each"),
            value_option(
                "threshold",
                ArgumentType::Number,
                "Percent change that counts, 5 by default",
            ),
            value_option(
                "floor",
                ArgumentType::Number,
                "Milliseconds below which a change is noise, 0.05 by default",
            ),
            value_option(
                "sigma",
                ArgumentType::Number,
                "Standard errors a change must exceed, 3 by default",
            ),
            flag_option(
                "fail-on-regression",
                "Exit nonzero when the frame got slower",
            ),
        ]),
        CommandSpec::new(
            "profile",
            "trace",
            "Convert a capture to a Chrome trace for Perfetto",
            profile_trace,
        )
        .without_project()
        .reporting_schema()
        .with_arguments(vec![
            capture(),
            required(
                "output",
                ArgumentType::Path,
                "Where to write the trace JSON",
            ),
        ]),
    ]
}

/// Rounds a duration to three decimals.
fn rounded(value: f64) -> f64 {
    (value * DISPLAY_SCALE).round() / DISPLAY_SCALE
}

/// Resolves a path against the working directory.
fn resolve(context: &Context, text: &str) -> PathBuf {
    let path = Path::new(text);
    if path.is_absolute() {
        lexically_normal(path)
    } else {
        lexically_normal(&context.working_directory().join(path))
    }
}

/// The name of a profile track.
const fn track_name(track: Track) -> &'static str {
    match track {
        Track::Cpu => "cpu",
        Track::Gpu => "gpu",
        Track::Worker => "worker",
    }
}

/// Reads a capture file, with the messages of the capture reader.
fn load_capture(path: &Path) -> Result<Capture, String> {
    let bytes = std::fs::read(path).map_err(|_| format!("could not open {}", path.display()))?;
    let mut reader = Reader::new(0, false);
    reader.feed(&bytes);
    if !reader.error().is_empty() {
        return Err(format!("{}: {}", path.display(), reader.error()));
    }
    if !reader.has_header() {
        return Err(format!("{}: not a voxel profile capture", path.display()));
    }
    Ok(reader.into_capture())
}

/// The failure of a capture that cannot be read.
fn unreadable(problem: String, path: &Path) -> Failure {
    Failure::at(
        ExitCode::Document,
        "profile_unreadable",
        problem,
        generic(path),
    )
}

/// Loads a capture and summarises it, skipping the leading frames `--skip`
/// names.
fn load_summary(context: &Context, text: &str, call: &Invocation) -> Result<Summary, Failure> {
    let path = resolve(context, text);
    let capture = load_capture(&path).map_err(|problem| unreadable(problem, &path))?;
    let skip =
        stoull(&call.option_or("skip", "0")).map_err(|problem| unreadable(problem, &path))?;
    Ok(summarize(
        &capture,
        usize::try_from(skip).unwrap_or(usize::MAX),
        0,
    ))
}

/// Converts a frame time to a frame rate.
fn frames_per_second(milliseconds: f64) -> f64 {
    if milliseconds > 0.0 {
        MILLISECONDS_PER_SECOND / milliseconds
    } else {
        0.0
    }
}

/// Describes a frame time distribution as a row with percentiles and frame
/// rates.
fn distribution_row(path: &str, values: &Distribution, frames: usize) -> Value {
    let mut row = Value::object();
    row.set("path", path);
    row.set("track", "frame");
    row.set("mean_ms", rounded(values.mean_ms));
    row.set("self_ms", rounded(values.mean_ms));
    row.set("stddev_ms", rounded(values.stddev_ms));
    row.set("p50_ms", rounded(values.p50_ms));
    row.set("p95_ms", rounded(values.p95_ms));
    row.set("p99_ms", rounded(values.p99_ms));
    row.set("max_ms", rounded(values.max_ms));
    row.set("calls", Value::count(frames));
    row.set("fps", rounded(frames_per_second(values.mean_ms)));
    row.set("fps_1pct_low", rounded(frames_per_second(values.p99_ms)));
    row
}

/// Whether the `--track` option includes a track.
fn track_selected(call: &Invocation, track: Track) -> bool {
    let wanted = call.option_or("track", "all");
    wanted == "all" || wanted == track_name(track)
}

/// The statistic the `--sort` option names; the mean by default.
fn sort_key(statistic: &Statistic, key: &str) -> f64 {
    match key {
        "self" => statistic.self_ms,
        "p95" => statistic.p95_ms,
        "p99" => statistic.p99_ms,
        "max" => statistic.max_ms,
        _ => statistic.mean_ms,
    }
}

/// Selects the zones of the chosen tracks, ordered by `--sort` and limited by
/// `--top`.
fn ranked_zones<'a>(summary: &'a Summary, call: &Invocation) -> Result<Vec<&'a Statistic>, String> {
    let mut zones: Vec<&Statistic> = summary
        .zones
        .iter()
        .filter(|statistic| track_selected(call, statistic.track))
        .collect();
    let key = call.option_or("sort", "tree");
    if key != "tree" {
        zones.sort_by(|a, b| {
            sort_key(b, &key)
                .partial_cmp(&sort_key(a, &key))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let top = usize::try_from(stoull(&call.option_or("top", "0"))?).unwrap_or(usize::MAX);
    if top != 0 && zones.len() > top {
        zones.truncate(top);
    }
    Ok(zones)
}

/// The timing statistics of one zone used for comparison.
#[derive(Clone, Copy, Debug, Default)]
struct Timing {
    /// The mean time in milliseconds.
    mean_ms: f64,
    /// The 95th percentile in milliseconds.
    p95_ms: f64,
    /// The standard deviation in milliseconds.
    stddev_ms: f64,
    /// The number of frames measured.
    frames: f64,
}

/// Collects the frame and every zone's timing, keyed by track and path.
fn timings_of(summary: &Summary) -> BTreeMap<String, Timing> {
    let mut timings = BTreeMap::new();
    let frames = summary.frames as f64;
    timings.insert(
        "frame".to_owned(),
        Timing {
            mean_ms: summary.frame.mean_ms,
            p95_ms: summary.frame.p95_ms,
            stddev_ms: summary.frame.stddev_ms,
            frames,
        },
    );
    for statistic in &summary.zones {
        timings
            .entry(format!(
                "{}:{}",
                track_name(statistic.track),
                statistic.path
            ))
            .or_insert(Timing {
                mean_ms: statistic.mean_ms,
                p95_ms: statistic.p95_ms,
                stddev_ms: statistic.stddev_ms,
                frames,
            });
    }
    timings
}

/// The thresholds that decide whether a timing difference counts as a change.
struct ChangeRule {
    /// The percent change that counts.
    threshold_percent: f64,
    /// The milliseconds below which a change is noise.
    floor_ms: f64,
    /// The standard errors a change must exceed.
    sigma: f64,
}

/// The variance of the mean frame time, or zero without frames.
fn standard_error(timing: &Timing) -> f64 {
    if timing.frames > 0.0 {
        timing.stddev_ms * timing.stddev_ms / timing.frames
    } else {
        0.0
    }
}

/// The difference that is within measurement noise.
fn noise_band(base: &Timing, other: &Timing, rule: &ChangeRule) -> f64 {
    rule.sigma * (standard_error(base) + standard_error(other)).sqrt()
}

/// Classifies a zone as new, gone, same, slower or faster.
fn verdict(base: Option<&Timing>, other: Option<&Timing>, rule: &ChangeRule) -> &'static str {
    let Some(base) = base else {
        return "new";
    };
    let Some(other) = other else {
        return "gone";
    };
    let delta = other.mean_ms - base.mean_ms;
    if delta.abs() < rule.floor_ms
        || base.mean_ms <= 0.0
        || delta.abs() <= noise_band(base, other, rule)
    {
        return "same";
    }
    let change = delta / base.mean_ms * PERCENT;
    if change > rule.threshold_percent {
        "slower"
    } else if change < -rule.threshold_percent {
        "faster"
    } else {
        "same"
    }
}

/// Builds the slash-separated ancestor path of each zone.
fn zone_paths(capture: &Capture, zones: &[Zone]) -> Vec<String> {
    let mut paths: Vec<String> = vec![String::new(); zones.len()];
    for (index, zone) in zones.iter().enumerate() {
        let name = capture.name(zone.name);
        let parent = usize::try_from(zone.parent)
            .ok()
            .filter(|parent| *parent < index);
        paths[index] = match parent {
            Some(parent) => format!("{}/{name}", paths[parent]),
            None => name.to_owned(),
        };
    }
    paths
}

/// Appends one row per distinct zone path with its total time and call count.
fn push_zone_rows(out: &mut Value, capture: &Capture, section: &str, zones: &[Zone]) {
    let paths = zone_paths(capture, zones);
    let mut order: Vec<&str> = Vec::new();
    let mut totals: BTreeMap<&str, (f64, i64)> = BTreeMap::new();
    for (index, zone) in zones.iter().enumerate() {
        let path = paths[index].as_str();
        let entry = totals.entry(path).or_insert_with(|| {
            order.push(path);
            (0.0, 0)
        });
        entry.0 += zone.duration_ms;
        entry.1 += 1;
    }
    for path in order {
        let (milliseconds, calls) = totals[path];
        let mut row = Value::object();
        row.set("section", section);
        row.set("path", path);
        row.set("ms", rounded(milliseconds));
        row.set("calls", calls);
        out.push(row);
    }
}

/// Per-zone cost of a capture: mean, self and percentiles.
fn profile_summary(context: &mut Context, call: &Invocation) -> OpResult {
    let summary = match load_summary(context, call.argument(0), call) {
        Ok(summary) => summary,
        Err(failure) => return failure.into(),
    };
    let mut out = Value::array();
    out.push(distribution_row("frame", &summary.frame, summary.frames));
    if summary.gpu.mean_ms > 0.0 {
        out.push(distribution_row("gpu frame", &summary.gpu, summary.frames));
    }
    let zones = match ranked_zones(&summary, call) {
        Ok(zones) => zones,
        Err(reason) => return uncaught(reason),
    };
    for statistic in zones {
        let mut row = Value::object();
        row.set("path", statistic.path.as_str());
        row.set("track", track_name(statistic.track));
        row.set("mean_ms", rounded(statistic.mean_ms));
        row.set("self_ms", rounded(statistic.self_ms));
        row.set("stddev_ms", rounded(statistic.stddev_ms));
        row.set("p50_ms", rounded(statistic.p50_ms));
        row.set("p95_ms", rounded(statistic.p95_ms));
        row.set("p99_ms", rounded(statistic.p99_ms));
        row.set("max_ms", rounded(statistic.max_ms));
        row.set("calls", rounded(statistic.calls));
        out.push(row);
    }
    rows(out)
}

/// What startup, the first frame and warm-up cost.
fn profile_startup(context: &mut Context, call: &Invocation) -> OpResult {
    let path = resolve(context, call.argument(0));
    let capture = match load_capture(&path) {
        Ok(capture) => capture,
        Err(problem) => return unreadable(problem, &path).into(),
    };
    let mut out = Value::array();
    if let Some(startup) = &capture.startup {
        let mut total = Value::object();
        total.set("section", "startup");
        total.set("path", "startup");
        total.set("ms", rounded(startup.duration_ms));
        out.push(total);
        push_zone_rows(&mut out, &capture, "startup", &startup.cpu);
        push_zone_rows(&mut out, &capture, "startup workers", &startup.workers);
    }
    if let Some(first) = capture.frames.front() {
        let mut total = Value::object();
        total.set("section", "first frame");
        total.set("path", "frame");
        total.set("ms", rounded(first.duration_ms));
        out.push(total);
        push_zone_rows(&mut out, &capture, "first frame", &first.cpu);
        push_zone_rows(&mut out, &capture, "first frame gpu", &first.gpu);
    }
    let warmup: Vec<f64> = capture
        .frames
        .iter()
        .filter(|frame| frame.warmup)
        .map(|frame| frame.duration_ms)
        .collect();
    if let Some(&first) = warmup.first() {
        let slowest = warmup.iter().fold(
            first,
            |best, &value| if value > best { value } else { best },
        );
        let mut row = Value::object();
        row.set("section", "warmup");
        row.set("path", "slowest warm-up frame");
        row.set("ms", rounded(slowest));
        out.push(row);
        let mut count = Value::object();
        count.set("section", "warmup");
        count.set("path", "warm-up frames");
        count.set("ms", Value::count(warmup.len()));
        out.push(count);
    }
    rows(out)
}

/// The counters a capture recorded, with mean, min and max.
fn profile_counters(context: &mut Context, call: &Invocation) -> OpResult {
    let summary = match load_summary(context, call.argument(0), call) {
        Ok(summary) => summary,
        Err(failure) => return failure.into(),
    };
    let mut out = Value::array();
    for counter in &summary.counters {
        let mut row = Value::object();
        row.set("counter", counter.name.as_str());
        row.set("mean", rounded(counter.mean));
        row.set("min", rounded(counter.min));
        row.set("max", rounded(counter.max));
        row.set("last", rounded(counter.last));
        out.push(row);
    }
    rows(out)
}

/// What got slower or faster between two captures.
fn profile_compare(context: &mut Context, call: &Invocation) -> OpResult {
    let base = match load_summary(context, call.argument(0), call) {
        Ok(summary) => summary,
        Err(failure) => return failure.into(),
    };
    let other = match load_summary(context, call.argument(1), call) {
        Ok(summary) => summary,
        Err(failure) => return failure.into(),
    };
    let rule = match (
        stod(&call.option_or("threshold", "5")),
        stod(&call.option_or("floor", "0.05")),
        stod(&call.option_or("sigma", "3")),
    ) {
        (Ok(threshold_percent), Ok(floor_ms), Ok(sigma)) => ChangeRule {
            threshold_percent,
            floor_ms,
            sigma,
        },
        (Err(reason), _, _) | (_, Err(reason), _) | (_, _, Err(reason)) => {
            return uncaught(reason);
        }
    };
    let before = timings_of(&base);
    let after = timings_of(&other);
    let mut joined: BTreeMap<&str, (Option<Timing>, Option<Timing>)> = BTreeMap::new();
    for (key, timing) in &before {
        joined.entry(key.as_str()).or_default().0 = Some(*timing);
    }
    for (key, timing) in &after {
        joined.entry(key.as_str()).or_default().1 = Some(*timing);
    }
    let mut ordered: Vec<(f64, Value)> = Vec::new();
    let mut regressed = false;
    for (key, (first, second)) in &joined {
        let base_timing = first.unwrap_or_default();
        let other_timing = second.unwrap_or_default();
        let delta = other_timing.mean_ms - base_timing.mean_ms;
        let status = verdict(first.as_ref(), second.as_ref(), &rule);
        regressed = regressed || (status == "slower" && *key == "frame");
        let mut row = Value::object();
        row.set("path", *key);
        row.set("status", status);
        row.set("base_mean_ms", rounded(base_timing.mean_ms));
        row.set("other_mean_ms", rounded(other_timing.mean_ms));
        row.set("delta_ms", rounded(delta));
        row.set(
            "delta_percent",
            if base_timing.mean_ms > 0.0 {
                rounded(delta / base_timing.mean_ms * PERCENT)
            } else {
                0.0
            },
        );
        row.set(
            "noise_ms",
            rounded(noise_band(&base_timing, &other_timing, &rule)),
        );
        row.set("base_p95_ms", rounded(base_timing.p95_ms));
        row.set("other_p95_ms", rounded(other_timing.p95_ms));
        ordered.push((delta.abs(), row));
    }
    ordered.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Value::array();
    for (_, row) in ordered {
        out.push(row);
    }
    let mut result = rows(out);
    if regressed && call.flag("fail-on-regression") {
        result.failure = Some(Failure::new(
            ExitCode::Validation,
            "profile_regressed",
            "The frame is slower than the base capture",
        ));
    }
    result
}

/// Converts a capture to a Chrome trace for Perfetto.
fn profile_trace(context: &mut Context, call: &Invocation) -> OpResult {
    let source = resolve(context, call.argument(0));
    let target = resolve(context, call.argument(1));
    let mut out = Value::object();
    out.set("capture", generic(&source));
    out.set("output", generic(&target));
    if context.options().dry_run {
        return dry_run(out, "Trace");
    }
    let capture = match load_capture(&source) {
        Ok(capture) => capture,
        Err(problem) => return unreadable(problem, &source).into(),
    };
    if std::fs::write(&target, trace_json(&capture)).is_err() {
        return failed(
            ExitCode::Operation,
            "write_failed",
            format!("Could not write {}", generic(&target)),
        );
    }
    out.set("command", "Trace");
    fields(out)
}
