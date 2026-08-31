//! Entry point for the benchmark harness.
//!
//! Builds nothing of its own: it opens a device if one is there, runs what the
//! command line asked for, and writes the results out. See `bench/bench.zig`
//! for what a number here means, and `bench/src/options.zig` for the flags.
//!
//! The report goes to stdout and every diagnostic to stderr, so redirecting
//! stdout captures the report and nothing else. Blocks are written as they are
//! measured rather than at the end, because a full run is minutes.
//!
//! Exit code: 0 clean, 1 for a regression or a counter that changed against a
//! baseline, 2 when the run could not be measured or compared at all.
const std = @import("std");
const builtin = @import("builtin");
const v = @import("engine");
const bench = @import("bench");

const baseline = bench.baseline;
const capacity = bench.capacity;
const cases = bench.cases;
const document = bench.document;
const report = bench.report;
const run = bench.run;

const List = std.ArrayList(u8);
const Options = bench.Options;

/// Most bytes a recorded run may be, read back.
///
/// A document is a few hundred kilobytes at the widest; anything past this is
/// not one.
const baseline_limit: std.Io.Limit = .limited(16 << 20);

/// Run what the command line asked for and return its exit code.
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, `error.VulkanCall` from the renderer, and the file errors from
/// reading a baseline or writing a run.
pub fn main(init: std.process.Init.Minimal) !u8 {
    var debug_allocator: std.heap.DebugAllocator(.{}) = .init;
    defer _ = debug_allocator.deinit();
    const gpa = debug_allocator.allocator();

    var threaded: std.Io.Threaded = .init(gpa, .{
        .environ = init.environ,
        .argv0 = .init(init.args),
    });
    defer threaded.deinit();
    const io = threaded.io();

    var opts = try bench.options.parse(gpa, init.args);
    defer opts.deinit();

    return measure(gpa, io, &opts);
}

/// Everything after the command line has been read.
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, `error.VulkanCall` from the renderer, and the file errors from
/// reading a baseline or writing a run.
fn measure(gpa: std.mem.Allocator, io: std.Io, opts: *Options) !u8 {
    var out: List = .empty;
    defer out.deinit(gpa);

    if (opts.list) {
        try report.list(gpa, &out);
        try emit(io, &out);
        return baseline.ok;
    }
    if (!allowedMode(opts.*)) return baseline.incomparable;

    var gpu = openDevice(gpa, opts);
    defer if (gpu) |*device| device.close();
    const device: ?*v.Gpu = if (gpu == null) null else &gpu.?;

    const threads = v.World.workerCount(opts.threads);
    try report.header(gpa, &out, document.stampOf(opts.*, threads), deviceName(device));
    try emit(io, &out);

    var results: std.ArrayList(run.Result) = .empty;
    defer {
        for (results.items) |*result| result.deinit();
        results.deinit(gpa);
    }

    var sweeps: std.ArrayList(capacity.Sweep) = .empty;
    defer {
        for (sweeps.items) |*s| s.deinit();
        sweeps.deinit(gpa);
    }

    if (opts.runsScenes()) try measureScenes(gpa, io, opts.*, device, &results, &out);
    if (opts.runsCapacity()) try measureCapacity(gpa, io, opts.*, device, &sweeps, &out);

    if (sweeps.items.len > 0) {
        try report.capacitySummary(gpa, &out, sweeps.items, opts.*);
        try emit(io, &out);
    }

    var owned = try document.build(
        gpa,
        document.stampOf(opts.*, threads),
        results.items,
        sweeps.items,
    );
    defer owned.deinit();

    if (opts.json) |path| try writeRun(gpa, io, owned.value, path);
    const path = opts.baseline orelse return baseline.ok;
    return gate(gpa, io, owned.value, path, opts.*, &out);
}

/// Run every scene the options select, reporting each as it finishes.
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, and `error.VulkanCall` from the renderer.
fn measureScenes(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    device: ?*v.Gpu,
    out: *std.ArrayList(run.Result),
    text: *List,
) !void {
    for (cases.scenes) |entry| {
        if (!opts.selects(entry.name)) continue;
        log("running {s}", .{entry.name});

        const result = try run.measure(gpa, io, opts, entry, run.Plan.of(opts, entry), device);
        try out.append(gpa, result);
        try report.case(gpa, text, result);
        try emit(io, text);
    }
}

/// Sweep every axis the options select, reporting each as it finishes.
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, and `error.VulkanCall` from the renderer.
fn measureCapacity(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    device: ?*v.Gpu,
    out: *std.ArrayList(capacity.Sweep),
    text: *List,
) !void {
    for (cases.axes) |entry| {
        if (!opts.selects(entry.name)) continue;
        log("sweeping {s} from {d} to at most {d}", .{ entry.name, entry.start, entry.ceiling });

        const result = try capacity.sweep(gpa, io, opts, entry, device);
        try out.append(gpa, result);
        try report.sweep(gpa, text, result);
        try emit(io, text);
    }
}

/// Compare this run against the one recorded at `path` and report what moved.
///
/// Errors: `error.OutOfMemory`, the file errors from reading `path`, and
/// `std.json`'s parse errors for a file that is not a recorded run.
fn gate(
    gpa: std.mem.Allocator,
    io: std.Io,
    now: document.Document,
    path: []const u8,
    opts: Options,
    text: *List,
) !u8 {
    const bytes = try std.Io.Dir.cwd().readFileAlloc(io, path, gpa, baseline_limit);
    defer gpa.free(bytes);

    var parsed = try document.parse(gpa, bytes);
    defer parsed.deinit();

    var result = try baseline.compare(gpa, parsed.value, now, opts);
    defer result.deinit();

    try report.comparison(gpa, text, result, path, opts);
    try emit(io, text);
    return result.exitCode(opts.allow_counter_drift);
}

/// Write `doc` to `path`, or to stdout when `path` is `-`.
///
/// Errors: `error.OutOfMemory` and the file errors from creating `path`.
fn writeRun(
    gpa: std.mem.Allocator,
    io: std.Io,
    doc: document.Document,
    path: []const u8,
) !void {
    var text: List = .empty;
    defer text.deinit(gpa);
    try document.write(doc, gpa, &text);

    if (std.mem.eql(u8, path, "-")) return emit(io, &text);
    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = text.items });
    log("wrote {s}", .{path});
}

/// Open a headless device, or report why there is none and measure without one.
///
/// Clears `opts.render` when no device opened, so the stamp records what was
/// measured rather than what was asked for.
fn openDevice(gpa: std.mem.Allocator, opts: *Options) ?v.Gpu {
    if (!opts.render) return null;
    return v.Gpu.open(gpa, .{ .surface = null, .vsync = false }) catch |err| {
        var buf: [256]u8 = undefined;
        log("renderer unavailable ({s}); measuring the simulation alone", .{
            v.Gpu.describeError(err, &buf),
        });
        opts.render = false;
        return null;
    };
}

fn deviceName(device: ?*v.Gpu) ?[]const u8 {
    const open = device orelse return null;
    return open.deviceName();
}

/// Whether this build may be measured at all.
///
/// A Debug build's figures describe the debug build and nothing else, so the
/// run refuses rather than recording numbers someone will later compare
/// against a real one. `--allow-debug` says the numbers are wanted anyway.
fn allowedMode(opts: Options) bool {
    if (opts.allow_debug or builtin.mode == .ReleaseFast) return true;
    log("built in {s}, not ReleaseFast: these figures would describe the debug build", .{
        @tagName(builtin.mode),
    });
    log("build with -Doptimize=ReleaseFast, or pass --allow-debug to measure it anyway", .{});
    return false;
}

/// Write what has accumulated to stdout and clear it.
///
/// Errors: the file errors from writing to stdout.
fn emit(io: std.Io, text: *List) !void {
    if (text.items.len == 0) return;
    try std.Io.File.stdout().writeStreamingAll(io, text.items);
    text.clearRetainingCapacity();
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
