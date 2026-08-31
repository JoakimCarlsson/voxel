//! Comparing a run against a recorded one, and the exit code that follows.
//!
//! # What is compared, and how
//!
//! Three things, treated differently because they mean different things:
//!
//!   the stamp     must match, or nothing is compared. Two runs built or
//!                 configured differently are not measurements of the same
//!                 thing, and comparing them invents a regression or hides one.
//!   counters      must match exactly. They are deterministic, so a difference
//!                 is a behaviour change -- possibly the intended one, which is
//!                 what `--allow-counter-drift` says. The exception is
//!                 `gpu_render_ns`, which is a device duration living in a
//!                 counter; it is compared as a timing. See `measured`.
//!   timings       compared against a tolerance, because they are noisy. p50
//!                 and p95 of every zone, and a capacity limit that fell.
//!
//! A timing must clear both the tolerance and an absolute floor. A percentage
//! alone turns one descheduled frame in a microsecond-scale zone into a
//! twenty-fold regression; `Options.min_delta_ms` is what stops it.
//!
//! # The exit code
//!
//!   0  nothing to report, or notes only
//!   1  a regression, or a counter that changed
//!   2  the two runs are not comparable, so nothing was compared
//!
//! Allocation: `Comparison` owns an arena holding every line it produced.
//! Thread safety: none.
const std = @import("std");

const document = @import("document.zig");
const options = @import("options.zig");

const Document = document.Document;
const Options = options.Options;

/// Exit code for a run whose comparison found nothing.
pub const ok: u8 = 0;
/// Exit code for a regression or a counter that changed.
pub const failed: u8 = 1;
/// Exit code for two runs that cannot be compared at all.
pub const incomparable: u8 = 2;

/// What kind of difference a finding is.
pub const Kind = enum {
    /// The two runs were built or configured differently.
    stamp,
    /// A deterministic counter moved, so behaviour changed.
    counter,
    /// A zone got slower by more than the tolerance.
    timing,
    /// A capacity limit fell by more than the tolerance.
    capacity,
    /// A case or axis is on one side only.
    missing,
    /// A timing improved, which is worth printing and never a failure.
    improvement,
};

/// One difference between two runs.
pub const Finding = struct {
    kind: Kind,
    /// The case or axis it is about, or an empty name for a stamp finding.
    subject: []const u8,
    /// One line saying what moved and by how much. Owned by the comparison.
    detail: []const u8,

    /// Whether this finding on its own means the run failed.
    pub fn fails(self: Finding, allow_counter_drift: bool) bool {
        return switch (self.kind) {
            .timing, .capacity => true,
            .counter => !allow_counter_drift,
            .stamp, .missing, .improvement => false,
        };
    }
};

/// Everything comparing two runs found.
pub const Comparison = struct {
    arena: std.heap.ArenaAllocator,
    findings: []Finding,
    /// False when the stamps did not match and nothing past them was compared.
    comparable: bool,

    pub fn deinit(self: *Comparison) void {
        self.arena.deinit();
        self.* = undefined;
    }

    /// The exit code this comparison calls for.
    pub fn exitCode(self: Comparison, allow_counter_drift: bool) u8 {
        if (!self.comparable) return incomparable;
        for (self.findings) |finding| {
            if (finding.fails(allow_counter_drift)) return failed;
        }
        return ok;
    }

    /// Findings of one kind, for a report that groups them.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn of(self: Comparison, gpa: std.mem.Allocator, kind: Kind) ![]Finding {
        var out: std.ArrayList(Finding) = .empty;
        errdefer out.deinit(gpa);
        for (self.findings) |finding| {
            if (finding.kind == kind) try out.append(gpa, finding);
        }
        return out.toOwnedSlice(gpa);
    }
};

/// Compare `now` against the recorded `before`.
///
///   opts: supplies the tolerance and whether a stamp mismatch is overlooked
///
/// A stamp mismatch stops the comparison there, so the findings are the
/// mismatched fields and nothing else, unless `--ignore-stamp` was given.
///
/// Errors: `error.OutOfMemory`.
pub fn compare(
    gpa: std.mem.Allocator,
    before: Document,
    now: Document,
    opts: Options,
) !Comparison {
    var arena: std.heap.ArenaAllocator = .init(gpa);
    errdefer arena.deinit();
    const a = arena.allocator();

    var findings: std.ArrayList(Finding) = .empty;

    try compareStamps(a, before, now, &findings);
    const comparable = findings.items.len == 0 or opts.ignore_stamp;
    if (comparable) {
        try compareCases(a, before, now, opts, &findings);
        try compareSweeps(a, before, now, opts.tolerance, &findings);
    }

    return .{
        .arena = arena,
        .findings = try findings.toOwnedSlice(a),
        .comparable = comparable,
    };
}

/// Append one finding per stamp field that differs.
///
/// Errors: `error.OutOfMemory`.
fn compareStamps(
    a: std.mem.Allocator,
    before: Document,
    now: Document,
    out: *std.ArrayList(Finding),
) !void {
    if (before.version != now.version) try add(a, out, .stamp, "", "version {d} against {d}", .{
        before.version,
        now.version,
    });

    const old = before.stamp;
    const new = now.stamp;
    if (!std.mem.eql(u8, old.optimize, new.optimize))
        try add(a, out, .stamp, "", "optimize {s} against {s}", .{ old.optimize, new.optimize });
    if (old.fine_counters != new.fine_counters)
        try add(a, out, .stamp, "", "fine_counters {} against {}", .{ old.fine_counters, new.fine_counters });
    if (!std.mem.eql(u8, old.target, new.target))
        try add(a, out, .stamp, "", "target {s} against {s}", .{ old.target, new.target });
    if (old.threads != new.threads)
        try add(a, out, .stamp, "", "threads {d} against {d}", .{ old.threads, new.threads });
    if (old.render != new.render)
        try add(a, out, .stamp, "", "render {} against {}", .{ old.render, new.render });
    if (old.render_width != new.render_width or old.render_height != new.render_height)
        try add(a, out, .stamp, "", "render size {d}x{d} against {d}x{d}", .{
            old.render_width,
            old.render_height,
            new.render_width,
            new.render_height,
        });
}

/// Append a finding per case whose counters moved, whose timings regressed or
/// improved, or which is present on one side only.
///
/// Errors: `error.OutOfMemory`.
fn compareCases(
    a: std.mem.Allocator,
    before: Document,
    now: Document,
    opts: Options,
    out: *std.ArrayList(Finding),
) !void {
    for (now.cases) |new| {
        const old = before.case(new.name) orelse {
            try add(a, out, .missing, new.name, "not in the baseline", .{});
            continue;
        };
        try compareCounters(a, old, new, out);
        try compareZones(a, old, new, opts, out);
        try compareGpuTime(a, old, new, opts, out);
    }
    for (before.cases) |old| {
        if (now.case(old.name) == null)
            try add(a, out, .missing, old.name, "in the baseline but not in this run", .{});
    }
}

/// Append a finding per counter whose total moved, including one that appeared
/// or stopped firing.
///
/// Errors: `error.OutOfMemory`.
fn compareCounters(
    a: std.mem.Allocator,
    old: document.Case,
    new: document.Case,
    out: *std.ArrayList(Finding),
) !void {
    for (new.counters) |counter| {
        if (measured(counter.name)) continue;
        const was = totalOf(old.counters, counter.name) orelse {
            try add(a, out, .counter, new.name, "{s} appeared at {d}", .{ counter.name, counter.total });
            continue;
        };
        if (was != counter.total)
            try add(a, out, .counter, new.name, "{s} {d} against {d}", .{ counter.name, was, counter.total });
    }
    for (old.counters) |counter| {
        if (measured(counter.name)) continue;
        if (totalOf(new.counters, counter.name) == null)
            try add(a, out, .counter, new.name, "{s} stopped firing, was {d}", .{ counter.name, counter.total });
    }
}

/// Counters that hold a measurement rather than a count of events.
///
/// These are as noisy as a zone time and are compared as one. Every other
/// counter is deterministic, which is what makes an exact comparison of it
/// mean something.
fn measured(name: []const u8) bool {
    return std.mem.eql(u8, name, "gpu_render_ns");
}

/// Compare device render time, which lives in a counter but behaves like a zone.
///
/// Errors: `error.OutOfMemory`.
fn compareGpuTime(
    a: std.mem.Allocator,
    old: document.Case,
    new: document.Case,
    opts: Options,
    out: *std.ArrayList(Finding),
) !void {
    const was = totalOf(old.counters, "gpu_render_ns") orelse return;
    const holds = totalOf(new.counters, "gpu_render_ns") orelse return;
    try compareStat(
        a,
        new.name,
        "gpu_render",
        "per frame",
        perFrameMs(was, old.frames),
        perFrameMs(holds, new.frames),
        opts,
        out,
    );
}

/// Nanoseconds summed over a window as milliseconds per frame.
fn perFrameMs(total: u64, frames: u32) f64 {
    if (frames == 0) return 0;
    return @as(f64, @floatFromInt(total)) / @as(f64, @floatFromInt(frames)) / 1e6;
}

/// Append a finding per zone whose p50 or p95 moved past the tolerance.
///
/// Errors: `error.OutOfMemory`.
fn compareZones(
    a: std.mem.Allocator,
    old: document.Case,
    new: document.Case,
    opts: Options,
    out: *std.ArrayList(Finding),
) !void {
    for (new.zones) |zone| {
        const was = statOf(old.zones, zone.name) orelse continue;
        try compareStat(a, new.name, zone.name, "p50", was.p50, zone.ms.p50, opts, out);
        try compareStat(a, new.name, zone.name, "p95", was.p95, zone.ms.p95, opts, out);
    }
}

/// Append a regression or an improvement when one figure moved past both the
/// tolerance and the absolute floor, and nothing when it did not.
///
/// Both are required. The percentage alone reports scheduling noise in a zone
/// that costs microseconds; the floor alone misses a real regression in a zone
/// that is already the frame.
///
/// Errors: `error.OutOfMemory`.
fn compareStat(
    a: std.mem.Allocator,
    subject: []const u8,
    zone: []const u8,
    figure: []const u8,
    was: f64,
    now: f64,
    opts: Options,
    out: *std.ArrayList(Finding),
) !void {
    if (was <= 0) return;
    if (@abs(now - was) < opts.min_delta_ms) return;

    const tolerance = opts.tolerance;
    const change = (now - was) / was * 100.0;
    if (change > tolerance) {
        try add(a, out, .timing, subject, "{s} {s} {d:.3} ms against {d:.3} ms, {s}{d:.1}%", .{
            zone, figure, was, now, sign(change), change,
        });
    } else if (change < -tolerance) {
        try add(a, out, .improvement, subject, "{s} {s} {d:.3} ms against {d:.3} ms, {s}{d:.1}%", .{
            zone, figure, was, now, sign(change), change,
        });
    }
}

/// The leading `+` a rise needs, since a fall already prints its own `-`.
fn sign(change: f64) []const u8 {
    return if (change >= 0) "+" else "";
}

/// Append a finding per axis whose limit fell past the tolerance, rose past it,
/// or stopped for a different reason.
///
/// Errors: `error.OutOfMemory`.
fn compareSweeps(
    a: std.mem.Allocator,
    before: Document,
    now: Document,
    tolerance: f64,
    out: *std.ArrayList(Finding),
) !void {
    for (now.capacity) |new| {
        const old = before.sweep(new.axis) orelse {
            try add(a, out, .missing, new.axis, "not in the baseline", .{});
            continue;
        };
        if (!std.mem.eql(u8, old.stopped_by, new.stopped_by))
            try add(a, out, .missing, new.axis, "stopped by {s}, was {s}", .{
                new.stopped_by,
                old.stopped_by,
            });

        const was = if (old.limit) |rung| rung.voxels else 0;
        const holds = if (new.limit) |rung| rung.voxels else 0;
        if (was == 0) continue;

        const change = (@as(f64, @floatFromInt(holds)) - @as(f64, @floatFromInt(was))) /
            @as(f64, @floatFromInt(was)) * 100.0;
        if (change < -tolerance) {
            try add(a, out, .capacity, new.axis, "holds {d} voxels against {d}, {s}{d:.1}%", .{
                was, holds, sign(change), change,
            });
        } else if (change > tolerance) {
            try add(a, out, .improvement, new.axis, "holds {d} voxels against {d}, {s}{d:.1}%", .{
                was, holds, sign(change), change,
            });
        }
    }
}

/// The total of the counter called `name`, or null when it is not there.
fn totalOf(counters: []const document.Counter, name: []const u8) ?u64 {
    for (counters) |counter| {
        if (std.mem.eql(u8, counter.name, name)) return counter.total;
    }
    return null;
}

/// The times of the zone called `name`, or null when it is not there.
fn statOf(zones: []const document.Zone, name: []const u8) ?document.Stat {
    for (zones) |zone| {
        if (std.mem.eql(u8, zone.name, name)) return zone.ms;
    }
    return null;
}

/// Append one finding, formatting its line into the comparison's arena.
///
/// Errors: `error.OutOfMemory`.
fn add(
    a: std.mem.Allocator,
    out: *std.ArrayList(Finding),
    kind: Kind,
    subject: []const u8,
    comptime fmt: []const u8,
    args: anytype,
) !void {
    try out.append(a, .{
        .kind = kind,
        .subject = subject,
        .detail = try std.fmt.allocPrint(a, fmt, args),
    });
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A stamp two runs share unless a test changes one.
const matching: document.Stamp = .{
    .optimize = "ReleaseFast",
    .fine_counters = false,
    .threads = 8,
    .cpu_count = 16,
    .target = "x86_64-windows",
    .render = true,
    .render_width = 1920,
    .render_height = 1080,
    .frames = 600,
    .warmup = null,
};

/// A one-case run whose `frame` zone costs `ms` and whose `contacts` counter
/// reads `contacts`.
fn runOf(
    a: std.mem.Allocator,
    ms: f64,
    contacts: u64,
    stamp: document.Stamp,
) !Document {
    const zones = try a.alloc(document.Zone, 1);
    zones[0] = .{ .name = "frame", .ms = .{
        .samples = 600,
        .min = ms,
        .p50 = ms,
        .mean = ms,
        .p95 = ms,
        .p99 = ms,
        .max = ms,
        .stddev = 0,
    } };

    const counters = try a.alloc(document.Counter, 1);
    counters[0] = .{ .name = "contacts", .total = contacts };

    const scenes = try a.alloc(document.Case, 1);
    scenes[0] = .{
        .name = "pile",
        .stresses = "blocks",
        .scale = .{ .voxels = 100, .bodies = 2, .dynamic = 1, .chunks = 1, .bytes_peak = 64 },
        .frames = 600,
        .timer_ghz = 3.79,
        .rendered = true,
        .zones = zones,
        .counters = counters,
    };

    return .{
        .version = document.version,
        .stamp = stamp,
        .cases = scenes,
        .capacity = try a.alloc(document.Sweep, 0),
    };
}

/// The counters of a case that also recorded device render time.
///
/// Errors: `error.OutOfMemory`.
fn withGpu(a: std.mem.Allocator, gpu_ns: u64) ![]document.Counter {
    const counters = try a.alloc(document.Counter, 2);
    counters[0] = .{ .name = "contacts", .total = 100 };
    counters[1] = .{ .name = "gpu_render_ns", .total = gpu_ns };
    return counters;
}

/// Default options with the tolerance a test wants.
fn withTolerance(gpa: std.mem.Allocator, tolerance: f64) !Options {
    var opts = try options.parseWords(gpa, &.{});
    opts.tolerance = tolerance;
    return opts;
}

test "an unchanged run passes" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var result = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 4.0, 100, matching),
        opts,
    );
    defer result.deinit();

    try testing.expectEqual(@as(usize, 0), result.findings.len);
    try testing.expectEqual(ok, result.exitCode(false));
}

test "a rise past the tolerance is a regression and one inside it is not" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var inside = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 4.3, 100, matching),
        opts,
    );
    defer inside.deinit();
    try testing.expectEqual(ok, inside.exitCode(false));

    var past = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 5.0, 100, matching),
        opts,
    );
    defer past.deinit();
    try testing.expectEqual(failed, past.exitCode(false));
    try testing.expectEqual(Kind.timing, past.findings[0].kind);
}

test "a huge percentage on a microsecond zone is noise, not a regression" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var result = try compare(
        testing.allocator,
        try runOf(a, 0.010, 100, matching),
        try runOf(a, 0.030, 100, matching),
        opts,
    );
    defer result.deinit();

    try testing.expectEqual(@as(usize, 0), result.findings.len);
    try testing.expectEqual(ok, result.exitCode(false));
}

test "lowering the floor lets a small change through" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();
    opts.min_delta_ms = 0.001;

    var result = try compare(
        testing.allocator,
        try runOf(a, 0.010, 100, matching),
        try runOf(a, 0.030, 100, matching),
        opts,
    );
    defer result.deinit();

    try testing.expectEqual(Kind.timing, result.findings[0].kind);
}

test "device render time is compared as a timing, not as a counter" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var before = try runOf(a, 4.0, 100, matching);
    var now = try runOf(a, 4.0, 100, matching);
    before.cases[0].counters = try withGpu(a, 13_000_000);
    now.cases[0].counters = try withGpu(a, 46_000_000);

    var result = try compare(testing.allocator, before, now, opts);
    defer result.deinit();

    const counters = try result.of(testing.allocator, .counter);
    defer testing.allocator.free(counters);
    try testing.expectEqual(@as(usize, 0), counters.len);

    const timings = try result.of(testing.allocator, .timing);
    defer testing.allocator.free(timings);
    try testing.expectEqual(@as(usize, 1), timings.len);
    try testing.expect(std.mem.indexOf(u8, timings[0].detail, "gpu_render") != null);
}

test "an improvement is reported and never fails the run" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var result = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 2.0, 100, matching),
        opts,
    );
    defer result.deinit();

    try testing.expectEqual(Kind.improvement, result.findings[0].kind);
    try testing.expectEqual(ok, result.exitCode(false));
}

test "a counter that moved is reported apart from a timing, and can be allowed" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var result = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 4.0, 101, matching),
        opts,
    );
    defer result.deinit();

    const counters = try result.of(testing.allocator, .counter);
    defer testing.allocator.free(counters);
    try testing.expectEqual(@as(usize, 1), counters.len);

    const timings = try result.of(testing.allocator, .timing);
    defer testing.allocator.free(timings);
    try testing.expectEqual(@as(usize, 0), timings.len);

    try testing.expectEqual(failed, result.exitCode(false));
    try testing.expectEqual(ok, result.exitCode(true));
}

test "a mismatched stamp refuses to compare, and says which field" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var counted = matching;
    counted.fine_counters = true;

    var result = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 40.0, 999, counted),
        opts,
    );
    defer result.deinit();

    try testing.expect(!result.comparable);
    try testing.expectEqual(incomparable, result.exitCode(false));
    try testing.expectEqual(@as(usize, 1), result.findings.len);
    try testing.expectEqual(Kind.stamp, result.findings[0].kind);
    try testing.expect(std.mem.indexOf(u8, result.findings[0].detail, "fine_counters") != null);
}

test "ignoring the stamp compares anyway" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();
    opts.ignore_stamp = true;

    var counted = matching;
    counted.fine_counters = true;

    var result = try compare(
        testing.allocator,
        try runOf(a, 4.0, 100, matching),
        try runOf(a, 40.0, 100, counted),
        opts,
    );
    defer result.deinit();

    try testing.expect(result.comparable);
    try testing.expectEqual(failed, result.exitCode(false));
}

test "a case on one side only is reported and never fails the run" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var opts = try withTolerance(testing.allocator, 10);
    defer opts.deinit();

    var empty = try runOf(a, 4.0, 100, matching);
    empty.cases = try a.alloc(document.Case, 0);

    var result = try compare(testing.allocator, empty, try runOf(a, 4.0, 100, matching), opts);
    defer result.deinit();

    try testing.expectEqual(Kind.missing, result.findings[0].kind);
    try testing.expectEqual(ok, result.exitCode(false));
}
