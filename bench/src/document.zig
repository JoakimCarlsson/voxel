//! The shape a recorded run is written and read as.
//!
//! # Model
//!
//! Keys are stable snake_case, so a baseline recorded months ago still parses.
//! Renaming one breaks every recorded run, as renaming a counter does; `version`
//! is what a key changing meaning bumps.
//!
//! Zone and counter names are `core/profile`'s enum tag names. Zones and
//! counters that never fired are absent rather than zero.
//!
//! Derived ratios are not recorded. Each is a function of the zones and
//! counters that are, and `report.zig` regenerates them.
//!
//! `Stamp` is what the run was built and configured as; `baseline.zig` refuses
//! to compare two runs whose stamps differ.
//!
//! Allocation: `build` and `parse` each own an arena holding the whole
//! document. Thread safety: none.
const std = @import("std");
const builtin = @import("builtin");
const v = @import("engine");

const capacity = @import("capacity.zig");
const options = @import("options.zig");
const run = @import("run.zig");

const Options = options.Options;
const profile = v.profile;

/// Bumped when a key changes meaning, so an old baseline is refused rather than
/// misread.
pub const version: u32 = 1;

/// How the run was built and configured.
pub const Stamp = struct {
    optimize: []const u8,
    /// Whether `-Dprofile=true` compiled the per-voxel counters in. They sit in
    /// the innermost loops, so a run with them is not comparable to one
    /// without.
    fine_counters: bool,
    /// Simulation workers actually used, never the 0 that asks for a default.
    threads: u32,
    cpu_count: u32,
    target: []const u8,
    render: bool,
    render_width: u32,
    render_height: u32,
    frames: u32,
    /// The `--warmup` override, or null when each case chose its own.
    warmup: ?u32,
};

/// One distribution, in milliseconds.
pub const Stat = struct {
    samples: u32,
    min: f64,
    p50: f64,
    mean: f64,
    p95: f64,
    p99: f64,
    max: f64,
    stddev: f64,
};

/// One zone's per-frame times.
pub const Zone = struct {
    name: []const u8,
    ms: Stat,
};

/// One counter's total over the window.
pub const Counter = struct {
    name: []const u8,
    total: u64,
};

/// How much of the thing a case held.
pub const Scale = struct {
    voxels: u64,
    bodies: u32,
    dynamic: u32,
    /// Dynamic bodies still simulating, averaged over the measured frames.
    awake: u32,
    chunks: u32,
    bytes_peak: u64,
};

/// One measured case.
pub const Case = struct {
    name: []const u8,
    stresses: []const u8,
    scale: Scale,
    frames: u32,
    /// Measured timer rate. Zero means the machine had no timestamp counter,
    /// and every time in `zones` is zero too.
    timer_ghz: f64,
    rendered: bool,
    zones: []Zone,
    counters: []Counter,
};

/// One scale a sweep tried.
pub const Rung = struct {
    scale: u32,
    voxels: u64,
    bodies: u32,
    dynamic: u32,
    /// Dynamic bodies still simulating, averaged over the rung's frames.
    awake: u32,
    chunks: u32,
    bytes_peak: u64,
    p95_ms: f64,
    passed: bool,
};

/// One axis and where its budget broke.
pub const Sweep = struct {
    axis: []const u8,
    measures: []const u8,
    budget_ms: f64,
    /// `time`, `ceiling`, or `budget:<name>`. See `capacity.Stop`.
    stopped_by: []const u8,
    /// The largest scale that stayed inside the budget, or null when none did.
    limit: ?Rung,
    ladder: []Rung,
};

/// One recorded run.
pub const Document = struct {
    version: u32,
    stamp: Stamp,
    cases: []Case,
    capacity: []Sweep,

    /// The case called `name`, or null when the run has none.
    pub fn case(self: Document, name: []const u8) ?Case {
        for (self.cases) |entry| {
            if (std.mem.eql(u8, entry.name, name)) return entry;
        }
        return null;
    }

    /// The sweep of the axis called `name`, or null when the run has none.
    pub fn sweep(self: Document, name: []const u8) ?Sweep {
        for (self.capacity) |entry| {
            if (std.mem.eql(u8, entry.axis, name)) return entry;
        }
        return null;
    }
};

/// A document and the arena holding every string and slice in it.
pub const Owned = struct {
    arena: std.heap.ArenaAllocator,
    value: Document,

    pub fn deinit(self: *Owned) void {
        self.arena.deinit();
        self.* = undefined;
    }
};

/// What a document parses back to, which owns its arena the same way.
pub const Parsed = std.json.Parsed(Document);

/// The stamp for this build and these options.
///
///   threads: workers actually configured, from `World.workerCount`
pub fn stampOf(opts: Options, threads: u32) Stamp {
    return .{
        .optimize = @tagName(builtin.mode),
        .fine_counters = profile.fine,
        .threads = threads,
        .cpu_count = @intCast(std.Thread.getCpuCount() catch 0),
        .target = @tagName(builtin.cpu.arch) ++ "-" ++ @tagName(builtin.os.tag),
        .render = opts.render,
        .render_width = opts.render_width,
        .render_height = opts.render_height,
        .frames = opts.frames,
        .warmup = opts.warmup,
    };
}

/// Turn a finished run into the document it is recorded as.
///
/// The result owns an arena; nothing in it borrows from `results` or `sweeps`.
///
/// Errors: `error.OutOfMemory`.
pub fn build(
    gpa: std.mem.Allocator,
    stamp: Stamp,
    results: []const run.Result,
    sweeps: []const capacity.Sweep,
) !Owned {
    var arena: std.heap.ArenaAllocator = .init(gpa);
    errdefer arena.deinit();
    const a = arena.allocator();

    const doc: Document = .{
        .version = version,
        .stamp = stamp,
        .cases = try a.alloc(Case, results.len),
        .capacity = try a.alloc(Sweep, sweeps.len),
    };

    for (doc.cases, results) |*out, result| out.* = try caseOf(a, result);
    for (doc.capacity, sweeps) |*out, s| out.* = try sweepOf(a, s);

    return .{ .arena = arena, .value = doc };
}

/// One measured case as it is recorded.
///
/// Errors: `error.OutOfMemory`.
fn caseOf(a: std.mem.Allocator, result: run.Result) !Case {
    const zones = try a.alloc(Zone, result.zones.len);
    for (zones, result.zones) |*out, entry| out.* = .{
        .name = @tagName(entry.zone),
        .ms = .{
            .samples = entry.ms.samples,
            .min = entry.ms.min,
            .p50 = entry.ms.p50,
            .mean = entry.ms.mean,
            .p95 = entry.ms.p95,
            .p99 = entry.ms.p99,
            .max = entry.ms.max,
            .stddev = entry.ms.stddev,
        },
    };

    const counters = try a.alloc(Counter, result.counters.len);
    for (counters, result.counters) |*out, entry| out.* = .{
        .name = @tagName(entry.counter),
        .total = entry.total,
    };

    return .{
        .name = result.name,
        .stresses = result.stresses,
        .scale = .{
            .voxels = result.scale.voxels,
            .bodies = result.scale.bodies,
            .dynamic = result.scale.dynamic,
            .awake = result.scale.awake,
            .chunks = result.scale.chunks,
            .bytes_peak = result.scale.bytes_peak,
        },
        .frames = result.frames,
        .timer_ghz = result.timer_ghz,
        .rendered = result.rendered,
        .zones = zones,
        .counters = counters,
    };
}

/// One sweep as it is recorded.
///
/// Errors: `error.OutOfMemory`.
fn sweepOf(a: std.mem.Allocator, s: capacity.Sweep) !Sweep {
    var buf: [64]u8 = undefined;
    const ladder = try a.alloc(Rung, s.ladder.len);
    for (ladder, s.ladder) |*out, rung| out.* = rungOf(rung);

    return .{
        .axis = s.name,
        .measures = s.measures,
        .budget_ms = s.budget_ms,
        .stopped_by = try a.dupe(u8, s.stopped_by.write(&buf)),
        .limit = if (s.limit) |rung| rungOf(rung) else null,
        .ladder = ladder,
    };
}

fn rungOf(rung: capacity.Rung) Rung {
    return .{
        .scale = rung.scale,
        .voxels = rung.voxels,
        .bodies = rung.bodies,
        .dynamic = rung.dynamic,
        .awake = rung.awake,
        .chunks = rung.chunks,
        .bytes_peak = rung.bytes_peak,
        .p95_ms = rung.p95_ms,
        .passed = rung.passed,
    };
}

/// Append `doc` to `out` as one indented JSON object, terminated by a newline.
///
/// Errors: `error.OutOfMemory`.
pub fn write(doc: Document, gpa: std.mem.Allocator, out: *std.ArrayList(u8)) !void {
    var writing: std.Io.Writer.Allocating = .init(gpa);
    defer writing.deinit();

    std.json.Stringify.value(doc, .{ .whitespace = .indent_2 }, &writing.writer) catch
        return error.OutOfMemory;
    try out.appendSlice(gpa, writing.written());
    try out.append(gpa, '\n');
}

/// Read a recorded run back.
///
/// The result owns an arena; it borrows nothing from `text`.
///
/// Errors: `error.OutOfMemory`, and `std.json`'s parse errors for text that is
/// not a document of this shape.
pub fn parse(gpa: std.mem.Allocator, text: []const u8) !Parsed {
    return std.json.parseFromSlice(Document, gpa, text, .{});
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A document with one of everything, so a round trip covers every key.
fn sample(a: std.mem.Allocator) !Document {
    const zones = try a.alloc(Zone, 1);
    zones[0] = .{ .name = "frame", .ms = .{
        .samples = 3,
        .min = 1,
        .p50 = 2,
        .mean = 2.5,
        .p95 = 3,
        .p99 = 3.25,
        .max = 4,
        .stddev = 0.5,
    } };

    const counters = try a.alloc(Counter, 1);
    counters[0] = .{ .name = "contacts", .total = 99 };

    const scenes = try a.alloc(Case, 1);
    scenes[0] = .{
        .name = "pile",
        .stresses = "blocks on blocks",
        .scale = .{
            .voxels = 1000,
            .bodies = 5,
            .dynamic = 4,
            .awake = 2,
            .chunks = 3,
            .bytes_peak = 4096,
        },
        .frames = 3,
        .timer_ghz = 3.79,
        .rendered = true,
        .zones = zones,
        .counters = counters,
    };

    const rung: Rung = .{
        .scale = 8,
        .voxels = 512,
        .bodies = 2,
        .dynamic = 1,
        .awake = 1,
        .chunks = 1,
        .bytes_peak = 2048,
        .p95_ms = 4.5,
        .passed = true,
    };
    const ladder = try a.alloc(Rung, 1);
    ladder[0] = rung;

    const sweeps = try a.alloc(Sweep, 1);
    sweeps[0] = .{
        .axis = "bodies",
        .measures = "loose bodies at once",
        .budget_ms = 16.667,
        .stopped_by = "budget:chunks",
        .limit = rung,
        .ladder = ladder,
    };

    return .{
        .version = version,
        .stamp = .{
            .optimize = "ReleaseFast",
            .fine_counters = false,
            .threads = 8,
            .cpu_count = 16,
            .target = "x86_64-windows",
            .render = true,
            .render_width = 1920,
            .render_height = 1080,
            .frames = 3,
            .warmup = null,
        },
        .cases = scenes,
        .capacity = sweeps,
    };
}

test "a written run parses back and writes the same bytes" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();

    const doc = try sample(arena.allocator());

    var first: std.ArrayList(u8) = .empty;
    defer first.deinit(testing.allocator);
    try write(doc, testing.allocator, &first);

    var parsed = try parse(testing.allocator, first.items);
    defer parsed.deinit();

    var second: std.ArrayList(u8) = .empty;
    defer second.deinit(testing.allocator);
    try write(parsed.value, testing.allocator, &second);

    try testing.expectEqualStrings(first.items, second.items);
}

test "a parsed run answers to the names a report prints" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();

    const doc = try sample(arena.allocator());
    var text: std.ArrayList(u8) = .empty;
    defer text.deinit(testing.allocator);
    try write(doc, testing.allocator, &text);

    var parsed = try parse(testing.allocator, text.items);
    defer parsed.deinit();

    try testing.expectEqualStrings("pile", parsed.value.case("pile").?.name);
    try testing.expect(parsed.value.case("nothing") == null);
    try testing.expectEqualStrings("budget:chunks", parsed.value.sweep("bodies").?.stopped_by);
    try testing.expect(parsed.value.sweep("nothing") == null);
}

test "a written run ends in one newline, so a file holds one document" {
    var arena: std.heap.ArenaAllocator = .init(testing.allocator);
    defer arena.deinit();

    var text: std.ArrayList(u8) = .empty;
    defer text.deinit(testing.allocator);
    try write(try sample(arena.allocator()), testing.allocator, &text);

    try testing.expectEqual(@as(u8, '\n'), text.items[text.items.len - 1]);
    try testing.expectEqual(@as(u8, '}'), text.items[text.items.len - 2]);
}

test "the stamp records what would make two runs incomparable" {
    var opts = try options.parseWords(testing.allocator, &.{ "--frames", "12", "--no-render" });
    defer opts.deinit();

    const stamp = stampOf(opts, 4);
    try testing.expectEqual(@as(u32, 12), stamp.frames);
    try testing.expectEqual(@as(u32, 4), stamp.threads);
    try testing.expect(!stamp.render);
    try testing.expectEqual(profile.fine, stamp.fine_counters);
    try testing.expect(stamp.warmup == null);
}

test "building a document from no results still writes a valid one" {
    var owned = try build(testing.allocator, .{
        .optimize = "ReleaseFast",
        .fine_counters = false,
        .threads = 1,
        .cpu_count = 1,
        .target = "x86_64-windows",
        .render = false,
        .render_width = 1,
        .render_height = 1,
        .frames = 0,
        .warmup = null,
    }, &.{}, &.{});
    defer owned.deinit();

    var text: std.ArrayList(u8) = .empty;
    defer text.deinit(testing.allocator);
    try write(owned.value, testing.allocator, &text);

    var parsed = try parse(testing.allocator, text.items);
    defer parsed.deinit();
    try testing.expectEqual(@as(usize, 0), parsed.value.cases.len);
    try testing.expectEqual(version, parsed.value.version);
}
