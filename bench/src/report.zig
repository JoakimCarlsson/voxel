//! The human-readable tables.
//!
//! # How to read one
//!
//! The zone table is per-frame times, not totals: `p95` is what a bad frame
//! costs and `p50` what a normal one costs, and a gap between them is a phase
//! that spikes. `% frame` is that zone's share of the frame's own median.
//!
//! The derived block is what to read first when a number looks wrong: a total
//! says where the time went and a ratio says why. Each ratio carries a line on
//! what a bad value means.
//!
//! The capacity block is the answer to how many of a thing fit. Read
//! `stopped by` beside it: a limit the frame budget set and a limit an engine
//! budget set are different answers.
//!
//! Everything here is regenerated from a live run. A recorded one is
//! `document.zig`; nothing is written twice.
//!
//! Allocation: appends to the caller's list, which owns the bytes. Thread
//! safety: none.
const std = @import("std");
const v = @import("engine");

const baseline = @import("baseline.zig");
const capacity = @import("capacity.zig");
const cases = @import("cases.zig");
const document = @import("document.zig");
const options = @import("options.zig");
const run = @import("run.zig");

const Options = options.Options;
const List = std.ArrayList(u8);
const profile = v.profile;

/// What the run was, above everything it measured.
///
///   device: the device that was opened, or null when none was
///
/// Errors: `error.OutOfMemory`.
pub fn header(
    gpa: std.mem.Allocator,
    out: *List,
    stamp: document.Stamp,
    device: ?[]const u8,
) !void {
    try out.print(gpa, "voxel-destruction bench\n", .{});
    try out.print(gpa, "  build     {s}, fine counters {}, {s}\n", .{
        stamp.optimize,
        stamp.fine_counters,
        stamp.target,
    });
    try out.print(gpa, "  frames    {d} measured, {d} simulation workers of {d} CPUs\n", .{
        stamp.frames,
        stamp.threads,
        stamp.cpu_count,
    });
    if (device) |name| {
        try out.print(gpa, "  render    {d}x{d} on {s}\n", .{
            stamp.render_width,
            stamp.render_height,
            name,
        });
    } else {
        try out.print(gpa, "  render    off; these are the simulation's figures alone\n", .{});
    }
}

/// One case: what it holds, what each phase cost, and the ratios that explain it.
///
/// Errors: `error.OutOfMemory`.
pub fn case(gpa: std.mem.Allocator, out: *List, result: run.Result) !void {
    var voxels: [32]u8 = undefined;
    var bytes: [32]u8 = undefined;

    try out.print(gpa, "\n=== {s} ===\n", .{result.name});
    try out.print(gpa, "  stresses  {s}\n", .{result.stresses});
    try out.print(gpa, "  holds     {s} voxels, {d} bodies ({d} dynamic), {d} chunks, {s} peak\n", .{
        grouped(result.scale.voxels, &voxels),
        result.scale.bodies,
        result.scale.dynamic,
        result.scale.chunks,
        size(result.scale.bytes_peak, &bytes),
    });
    try out.print(gpa, "  measured  {d} frames at {d:.3} GHz\n\n", .{
        result.frames,
        result.timer_ghz,
    });

    try zones(gpa, out, result);
    try counters(gpa, out, result);
    try derived(gpa, out, result);
}

/// The per-frame time of every zone that ran.
///
/// Errors: `error.OutOfMemory`.
fn zones(gpa: std.mem.Allocator, out: *List, result: run.Result) !void {
    const whole = result.frame().p50;
    try out.print(gpa, "  {s: <14}{s: >9}{s: >9}{s: >9}{s: >9}{s: >9}\n", .{
        "zone", "p50 ms", "p95 ms", "p99 ms", "max ms", "% frame",
    });
    for (result.zones) |entry| {
        const share = if (whole > 0) entry.ms.p50 / whole * 100.0 else 0;
        try out.print(gpa, "  {s: <14}{d: >9.3}{d: >9.3}{d: >9.3}{d: >9.3}{d: >9.1}\n", .{
            @tagName(entry.zone),
            entry.ms.p50,
            entry.ms.p95,
            entry.ms.p99,
            entry.ms.max,
            share,
        });
    }
}

/// Every counter that fired, as a per-frame rate.
///
/// Errors: `error.OutOfMemory`.
fn counters(gpa: std.mem.Allocator, out: *List, result: run.Result) !void {
    if (result.counters.len == 0) return;
    const frames: f64 = @floatFromInt(@max(1, result.frames));

    try out.print(gpa, "\n  counters (per frame)\n", .{});
    for (result.counters) |entry| {
        try out.print(gpa, "    {s: <28}{d: >14.2}\n", .{
            @tagName(entry.counter),
            @as(f64, @floatFromInt(entry.total)) / frames,
        });
    }
}

/// The profiler's ratios, each with what a bad value means.
///
/// Errors: `error.OutOfMemory`.
fn derived(gpa: std.mem.Allocator, out: *List, result: run.Result) !void {
    if (result.derived.len == 0) return;

    try out.print(gpa, "\n  derived\n", .{});
    for (result.derived) |entry| {
        try out.print(gpa, "    {s: <28}{d: >14.3} {s: <6} {s}\n", .{
            entry.name,
            entry.value,
            entry.unit,
            entry.hint,
        });
    }
}

/// One axis: the ladder it climbed and where it stopped.
///
/// Errors: `error.OutOfMemory`.
pub fn sweep(gpa: std.mem.Allocator, out: *List, s: capacity.Sweep) !void {
    var stop: [64]u8 = undefined;
    var voxels: [32]u8 = undefined;

    try out.print(gpa, "\n=== capacity: {s} ===\n", .{s.name});
    try out.print(gpa, "  measures  {s}\n", .{s.measures});
    try out.print(gpa, "  budget    {d:.2} ms per frame, read against p95\n\n", .{s.budget_ms});

    try out.print(gpa, "  {s: <10}{s: >14}{s: >9}{s: >11}{s: >8}\n", .{
        "scale", "voxels", "bodies", "p95 ms", "verdict",
    });
    for (s.ladder) |rung| {
        try out.print(gpa, "  {d: <10}{s: >14}{d: >9}{d: >11.3}{s: >8}\n", .{
            rung.scale,
            grouped(rung.voxels, &voxels),
            rung.bodies,
            rung.p95_ms,
            if (rung.passed) "ok" else "over",
        });
    }

    try out.print(gpa, "\n  stopped by {s}\n", .{s.stopped_by.write(&stop)});
    if (s.limit) |rung| {
        var bytes: [32]u8 = undefined;
        try out.print(gpa, "  limit      {s} voxels, {d} bodies, {d} chunks, {s} peak, {d:.1} bytes per voxel\n", .{
            grouped(rung.voxels, &voxels),
            rung.bodies,
            rung.chunks,
            size(rung.bytes_peak, &bytes),
            s.bytesPerVoxel(),
        });
    } else {
        try out.print(gpa, "  limit      none: the first scale tried was already over budget\n", .{});
    }
}

/// The one block that answers how many of each thing fit at once.
///
/// Errors: `error.OutOfMemory`.
pub fn capacitySummary(
    gpa: std.mem.Allocator,
    out: *List,
    sweeps: []const capacity.Sweep,
    opts: Options,
) !void {
    if (sweeps.len == 0) return;

    try out.print(gpa, "\n=== capacity at {d:.2} ms p95 ===\n", .{opts.budget_ms});
    for (sweeps) |s| {
        var stop: [64]u8 = undefined;
        var voxels: [32]u8 = undefined;
        var bytes: [32]u8 = undefined;
        if (s.limit) |rung| {
            try out.print(gpa, "  {s: <16}{s: >14} voxels  {d: >6} bodies  {s: >10}   stopped by {s}\n", .{
                s.name,
                grouped(rung.voxels, &voxels),
                rung.bodies,
                size(rung.bytes_peak, &bytes),
                s.stopped_by.write(&stop),
            });
        } else {
            try out.print(gpa, "  {s: <16}{s: >14}\n", .{ s.name, "over at the first scale" });
        }
    }
}

/// The cases and axes this build knows, and what each one is for.
///
/// Errors: `error.OutOfMemory`.
pub fn list(gpa: std.mem.Allocator, out: *List) !void {
    try out.print(gpa, "scenes\n", .{});
    for (cases.scenes) |entry| {
        try out.print(gpa, "  {s: <16}{s}\n", .{ entry.name, entry.stresses });
    }
    try out.print(gpa, "\ncapacity axes\n", .{});
    for (cases.axes) |entry| {
        try out.print(gpa, "  {s: <16}{s}\n", .{ entry.name, entry.measures });
    }
}

/// What comparing this run against a recorded one found.
///
///   path: the baseline that was read, named so a failing run says which
///
/// Errors: `error.OutOfMemory`.
pub fn comparison(
    gpa: std.mem.Allocator,
    out: *List,
    result: baseline.Comparison,
    path: []const u8,
    opts: Options,
) !void {
    try out.print(gpa, "\n=== against {s} ===\n", .{path});

    if (!result.comparable) {
        try out.print(gpa, "  not comparable; nothing was checked\n", .{});
        try group(gpa, out, result, .stamp, "  built or configured differently");
        try out.print(gpa, "\n  pass --ignore-stamp to compare anyway\n", .{});
        return;
    }

    try group(gpa, out, result, .timing, "  slower");
    try group(gpa, out, result, .capacity, "  holds less");
    try group(gpa, out, result, .counter, "  behaviour changed");
    try group(gpa, out, result, .improvement, "  faster");
    try group(gpa, out, result, .missing, "  only on one side");
    try group(gpa, out, result, .stamp, "  built or configured differently");

    if (result.exitCode(opts.allow_counter_drift) == baseline.ok) {
        try out.print(gpa, "  nothing over the {d:.1}% tolerance\n", .{opts.tolerance});
    }
}

/// One heading and the findings under it, or nothing when there are none.
///
/// Errors: `error.OutOfMemory`.
fn group(
    gpa: std.mem.Allocator,
    out: *List,
    result: baseline.Comparison,
    kind: baseline.Kind,
    heading: []const u8,
) !void {
    const findings = try result.of(gpa, kind);
    defer gpa.free(findings);
    if (findings.len == 0) return;

    try out.print(gpa, "{s}\n", .{heading});
    for (findings) |finding| {
        if (finding.subject.len == 0) {
            try out.print(gpa, "    {s}\n", .{finding.detail});
        } else {
            try out.print(gpa, "    {s: <16}{s}\n", .{ finding.subject, finding.detail });
        }
    }
}

/// `n` with thousands separators, written into `out`.
///
/// `out` must hold at least 26 bytes, which is the widest a `u64` grouped this
/// way can be. A buffer too small gives the ungrouped digits.
pub fn grouped(n: u64, out: []u8) []const u8 {
    var digits: [20]u8 = undefined;
    const text = std.fmt.bufPrint(&digits, "{d}", .{n}) catch return "?";
    const separators = (text.len - 1) / 3;
    if (text.len + separators > out.len) return std.fmt.bufPrint(out, "{d}", .{n}) catch "?";

    var written: usize = 0;
    for (text, 0..) |digit, i| {
        if (i > 0 and (text.len - i) % 3 == 0) {
            out[written] = ' ';
            written += 1;
        }
        out[written] = digit;
        written += 1;
    }
    return out[0..written];
}

/// `bytes` as the largest unit it fills, written into `out`.
///
/// `out` must hold at least 16 bytes.
pub fn size(bytes: u64, out: []u8) []const u8 {
    const kb = 1024.0;
    const value: f64 = @floatFromInt(bytes);
    const printed = if (value >= kb * kb * kb)
        std.fmt.bufPrint(out, "{d:.1} GB", .{value / (kb * kb * kb)})
    else if (value >= kb * kb)
        std.fmt.bufPrint(out, "{d:.1} MB", .{value / (kb * kb)})
    else if (value >= kb)
        std.fmt.bufPrint(out, "{d:.1} kB", .{value / kb})
    else
        std.fmt.bufPrint(out, "{d} B", .{bytes});
    return printed catch "?";
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "numbers are grouped so a capacity figure can be read at a glance" {
    var buf: [32]u8 = undefined;
    try testing.expectEqualStrings("0", grouped(0, &buf));
    try testing.expectEqualStrings("999", grouped(999, &buf));
    try testing.expectEqualStrings("1 000", grouped(1000, &buf));
    try testing.expectEqualStrings("2 097 152", grouped(2_097_152, &buf));
}

test "grouping a number too wide for the buffer still prints the digits" {
    var buf: [4]u8 = undefined;
    try testing.expectEqualStrings("1000", grouped(1000, &buf));
}

test "sizes take the largest unit they fill" {
    var buf: [16]u8 = undefined;
    try testing.expectEqualStrings("512 B", size(512, &buf));
    try testing.expectEqualStrings("1.0 kB", size(1024, &buf));
    try testing.expectEqualStrings("2.0 MB", size(2 * 1024 * 1024, &buf));
    try testing.expectEqualStrings("1.5 GB", size(1536 * 1024 * 1024, &buf));
}

test "the case list names every case and axis" {
    var out: List = .empty;
    defer out.deinit(testing.allocator);
    try list(testing.allocator, &out);

    for (cases.scenes) |entry| {
        try testing.expect(std.mem.indexOf(u8, out.items, entry.name) != null);
    }
    for (cases.axes) |entry| {
        try testing.expect(std.mem.indexOf(u8, out.items, entry.name) != null);
    }
}

test "the header says when nothing was rendered" {
    var opts = try options.parseWords(testing.allocator, &.{"--no-render"});
    defer opts.deinit();

    var out: List = .empty;
    defer out.deinit(testing.allocator);
    try header(testing.allocator, &out, document.stampOf(opts, 4), null);

    try testing.expect(std.mem.indexOf(u8, out.items, "render    off") != null);
}

test "a case with nothing measured still prints its name and what it holds" {
    const result: run.Result = .{
        .gpa = testing.allocator,
        .name = "empty",
        .stresses = "nothing at all",
        .scale = .{ .voxels = 1_234_567, .bytes_peak = 4096 },
        .frames = 0,
        .timer_ghz = 0,
        .rendered = false,
        .zones = &.{},
        .counters = &.{},
        .derived = &.{},
    };

    var out: List = .empty;
    defer out.deinit(testing.allocator);
    try case(testing.allocator, &out, result);

    try testing.expect(std.mem.indexOf(u8, out.items, "empty") != null);
    try testing.expect(std.mem.indexOf(u8, out.items, "1 234 567") != null);
    try testing.expect(std.mem.indexOf(u8, out.items, "4.0 kB") != null);
}

test "a sweep that never passed says so rather than printing a limit" {
    const s: capacity.Sweep = .{
        .gpa = testing.allocator,
        .name = "bodies",
        .measures = "how many",
        .budget_ms = 16.667,
        .stopped_by = .time,
        .limit = null,
        .ladder = &.{},
    };

    var out: List = .empty;
    defer out.deinit(testing.allocator);
    try sweep(testing.allocator, &out, s);

    try testing.expect(std.mem.indexOf(u8, out.items, "already over budget") != null);
    try testing.expect(std.mem.indexOf(u8, out.items, "stopped by time") != null);
}
