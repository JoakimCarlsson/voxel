//! Command line for the benchmark harness.
//!
//! Every default is what a bare `make bench` uses. Anything that changes what
//! is measured -- frames, warmup, threads, resolution, whether the renderer
//! runs -- is recorded in the run's stamp, so a baseline taken under one set
//! cannot be silently compared against another. See `document.zig`.
//!
//! Allocation: `parse` duplicates the path and name arguments it keeps;
//! `Options.deinit` frees them. Thread safety: none.
const std = @import("std");

/// What the run does.
pub const Mode = enum {
    /// The fixed scenes, at the scale each case declares.
    scenes,
    /// The scaling sweeps, which report how many of a thing fit in the budget.
    capacity,
    /// Both, scenes first.
    all,
};

/// Everything the command line can set.
pub const Options = struct {
    gpa: std.mem.Allocator,
    mode: Mode = .all,
    /// One case or one axis by name, or null for every one of them.
    only: ?[]const u8 = null,
    /// Frames measured per case, after the warmup.
    frames: u32 = 600,
    /// Frames run and discarded before the measurement window opens, or null to
    /// let each case choose. See `warmupFor`.
    warmup: ?u32 = null,
    /// Simulation worker tasks. 0 asks for one per logical CPU.
    threads: u32 = 0,
    /// Render target width in pixels; the height follows at 16:9.
    render_width: u32 = 1920,
    render_height: u32 = 1080,
    /// Open a device and render each frame. False measures the simulation alone.
    render: bool = true,
    /// Frame time a capacity sweep must stay under, in milliseconds, read
    /// against p95.
    budget_ms: f64 = 1000.0 / 60.0,
    /// Where to write the machine-readable run, `-` for stdout, or null for none.
    json: ?[]const u8 = null,
    /// A recorded run to compare against, or null to compare against nothing.
    baseline: ?[]const u8 = null,
    /// Percentage a timing may rise before it counts as a regression.
    tolerance: f64 = 10,
    /// Milliseconds a timing must move by, on top of the tolerance, before it
    /// counts at all. See `default_min_delta_ms`.
    min_delta_ms: f64 = default_min_delta_ms,
    /// Compare against a baseline whose stamp does not match this run's.
    ignore_stamp: bool = false,
    /// Report a counter difference without failing on it.
    allow_counter_drift: bool = false,
    /// Measure outside ReleaseFast, where the figures describe the debug build
    /// and nothing else.
    allow_debug: bool = false,
    /// Print the cases and axes, measuring nothing.
    list: bool = false,

    pub fn deinit(self: *Options) void {
        if (self.only) |s| self.gpa.free(s);
        if (self.json) |s| self.gpa.free(s);
        if (self.baseline) |s| self.gpa.free(s);
        self.* = undefined;
    }

    /// Whether the scene cases run under this mode.
    pub fn runsScenes(self: Options) bool {
        return self.mode != .capacity;
    }

    /// Whether the capacity sweeps run under this mode.
    pub fn runsCapacity(self: Options) bool {
        return self.mode != .scenes;
    }

    /// Whether `name` is one of the cases or axes this run covers.
    pub fn selects(self: Options, name: []const u8) bool {
        const only = self.only orelse return true;
        return std.mem.eql(u8, only, name);
    }

    /// Frames to discard before measuring a case that asks for `wanted`.
    ///
    /// An explicit `--warmup` wins over every case, so one flag can shorten a
    /// whole run; otherwise the case's own figure stands, and a case with no
    /// opinion gets `default_warmup`.
    pub fn warmupFor(self: Options, wanted: ?u32) u32 {
        return self.warmup orelse wanted orelse default_warmup;
    }
};

/// Milliseconds a timing must move by before a comparison reports it.
///
/// A percentage on its own is useless on a zone that costs microseconds: one
/// descheduled frame turns 0.01 ms into 0.2 ms and reads as a twenty-fold
/// regression. A change must clear both this and the tolerance to be a finding.
pub const default_min_delta_ms: f64 = 0.05;

/// Frames discarded before measuring, for a case with no opinion of its own.
///
/// Two seconds of simulation at `config.dt`: long enough for a dropped stack to
/// land and for the debris phase to settle what it can.
pub const default_warmup: u32 = 120;

/// Parse the command line, falling back to `Options` defaults.
///
/// Skips argv[0]. A bare word is the mode; an unrecognised flag is ignored, as
/// the demo's own parser does. A flag that takes a value consumes the next
/// argument, and a value that will not parse fails rather than silently
/// falling back to a default.
///
/// Errors: `error.OutOfMemory`, and the `std.fmt` parse errors for a numeric
/// argument that is not a number.
pub fn parse(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next();

    var words: std.ArrayList([]const u8) = .empty;
    defer {
        for (words.items) |w| gpa.free(w);
        words.deinit(gpa);
    }
    while (it.next()) |arg| try words.append(gpa, try gpa.dupe(u8, arg));

    return parseWords(gpa, words.items);
}

/// `parse` over an argument list that has already been decoded, without argv[0].
///
/// Errors: `error.OutOfMemory`, and the `std.fmt` parse errors for a numeric
/// argument that is not a number.
pub fn parseWords(gpa: std.mem.Allocator, words: []const []const u8) !Options {
    var opts: Options = .{ .gpa = gpa };
    errdefer opts.deinit();

    var pending: enum {
        none,
        only,
        frames,
        warmup,
        threads,
        width,
        budget_ms,
        json,
        baseline,
        tolerance,
        min_delta_ms,
    } = .none;

    for (words) |arg| {
        switch (pending) {
            .only => opts.only = try replace(gpa, opts.only, arg),
            .json => opts.json = try replace(gpa, opts.json, arg),
            .baseline => opts.baseline = try replace(gpa, opts.baseline, arg),
            .frames => opts.frames = try std.fmt.parseInt(u32, arg, 10),
            .warmup => opts.warmup = try std.fmt.parseInt(u32, arg, 10),
            .threads => opts.threads = try std.fmt.parseInt(u32, arg, 10),
            .width => {
                opts.render_width = try std.fmt.parseInt(u32, arg, 10);
                opts.render_height = @max(1, opts.render_width * 9 / 16);
            },
            .budget_ms => opts.budget_ms = try std.fmt.parseFloat(f64, arg),
            .tolerance => opts.tolerance = try std.fmt.parseFloat(f64, arg),
            .min_delta_ms => opts.min_delta_ms = try std.fmt.parseFloat(f64, arg),
            .none => {
                try applyWord(&opts, arg, &pending);
                continue;
            },
        }
        pending = .none;
    }
    return opts;
}

/// Apply one argument that is not the value of a preceding flag, setting
/// `pending` when it is a flag that takes one.
///
/// Errors: the `std.fmt` parse errors are the caller's; this one cannot fail.
fn applyWord(opts: *Options, arg: []const u8, pending: anytype) !void {
    if (std.mem.eql(u8, arg, "--no-render")) {
        opts.render = false;
    } else if (std.mem.eql(u8, arg, "--ignore-stamp")) {
        opts.ignore_stamp = true;
    } else if (std.mem.eql(u8, arg, "--allow-counter-drift")) {
        opts.allow_counter_drift = true;
    } else if (std.mem.eql(u8, arg, "--allow-debug")) {
        opts.allow_debug = true;
    } else if (std.mem.eql(u8, arg, "--list")) {
        opts.list = true;
    } else if (std.mem.eql(u8, arg, "--case")) {
        pending.* = .only;
    } else if (std.mem.eql(u8, arg, "--frames")) {
        pending.* = .frames;
    } else if (std.mem.eql(u8, arg, "--warmup")) {
        pending.* = .warmup;
    } else if (std.mem.eql(u8, arg, "--threads")) {
        pending.* = .threads;
    } else if (std.mem.eql(u8, arg, "--width")) {
        pending.* = .width;
    } else if (std.mem.eql(u8, arg, "--budget-ms")) {
        pending.* = .budget_ms;
    } else if (std.mem.eql(u8, arg, "--json")) {
        pending.* = .json;
    } else if (std.mem.eql(u8, arg, "--baseline")) {
        pending.* = .baseline;
    } else if (std.mem.eql(u8, arg, "--tolerance")) {
        pending.* = .tolerance;
    } else if (std.mem.eql(u8, arg, "--min-delta-ms")) {
        pending.* = .min_delta_ms;
    } else if (std.meta.stringToEnum(Mode, arg)) |mode| {
        opts.mode = mode;
    }
}

/// Free `old` and return a fresh copy of `text`.
///
/// Errors: `error.OutOfMemory`.
fn replace(gpa: std.mem.Allocator, old: ?[]const u8, text: []const u8) ![]const u8 {
    if (old) |s| gpa.free(s);
    return gpa.dupe(u8, text);
}

/// The usage text `--help` and a bad invocation both print.
pub const usage =
    \\bench [scenes|capacity|all]
    \\
    \\  --case NAME       run one case or one capacity axis
    \\  --frames N        measured frames per case (600)
    \\  --warmup N        frames discarded before measuring; overrides every case
    \\  --threads N       simulation workers; 0 is one per logical CPU
    \\  --width N         render width in pixels, height follows at 16:9 (1920)
    \\  --no-render       simulate only, opening no device
    \\  --budget-ms MS    frame time a capacity sweep must stay under (16.67)
    \\  --json PATH       write the machine-readable run; - is stdout
    \\  --baseline PATH   compare against a recorded run and gate on it
    \\  --tolerance PCT   rise a timing may take before it is a regression (10)
    \\  --min-delta-ms MS milliseconds a timing must also move by (0.05)
    \\  --ignore-stamp    compare against a baseline built differently
    \\  --allow-counter-drift   report a counter change without failing
    \\  --allow-debug     measure outside ReleaseFast
    \\  --list            print the cases and axes and measure nothing
    \\
;

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the defaults are what a bare run uses" {
    var opts = try parseWords(testing.allocator, &.{});
    defer opts.deinit();

    try testing.expectEqual(Mode.all, opts.mode);
    try testing.expectEqual(@as(u32, 600), opts.frames);
    try testing.expect(opts.render);
    try testing.expect(opts.only == null);
    try testing.expectApproxEqAbs(@as(f64, 16.666), opts.budget_ms, 1e-2);
}

test "a bare word picks the mode" {
    var scenes = try parseWords(testing.allocator, &.{"scenes"});
    defer scenes.deinit();
    try testing.expectEqual(Mode.scenes, scenes.mode);
    try testing.expect(scenes.runsScenes());
    try testing.expect(!scenes.runsCapacity());

    var capacity = try parseWords(testing.allocator, &.{"capacity"});
    defer capacity.deinit();
    try testing.expectEqual(Mode.capacity, capacity.mode);
    try testing.expect(!capacity.runsScenes());
    try testing.expect(capacity.runsCapacity());
}

test "flags that take a value consume the next argument" {
    var opts = try parseWords(testing.allocator, &.{
        "--frames", "30",   "--warmup", "5",      "--threads", "1",
        "--case",   "pile", "--json",   "a.json",
    });
    defer opts.deinit();

    try testing.expectEqual(@as(u32, 30), opts.frames);
    try testing.expectEqual(@as(u32, 5), opts.warmup);
    try testing.expectEqual(@as(u32, 1), opts.threads);
    try testing.expectEqualStrings("pile", opts.only.?);
    try testing.expectEqualStrings("a.json", opts.json.?);
}

test "an explicit warmup overrides what a case asked for" {
    var given = try parseWords(testing.allocator, &.{ "--warmup", "7" });
    defer given.deinit();
    try testing.expectEqual(@as(u32, 7), given.warmupFor(300));

    var absent = try parseWords(testing.allocator, &.{});
    defer absent.deinit();
    try testing.expectEqual(@as(u32, 300), absent.warmupFor(300));
    try testing.expectEqual(default_warmup, absent.warmupFor(null));
}

test "a render width sets a 16:9 height" {
    var opts = try parseWords(testing.allocator, &.{ "--width", "1280" });
    defer opts.deinit();

    try testing.expectEqual(@as(u32, 1280), opts.render_width);
    try testing.expectEqual(@as(u32, 720), opts.render_height);
}

test "an unrecognised argument is ignored" {
    var opts = try parseWords(testing.allocator, &.{ "--nonsense", "--no-render" });
    defer opts.deinit();

    try testing.expect(!opts.render);
}

test "a value that is not a number fails rather than falling back" {
    try testing.expectError(
        error.InvalidCharacter,
        parseWords(testing.allocator, &.{ "--frames", "many" }),
    );
}

test "a repeated path argument keeps the last and leaks nothing" {
    var opts = try parseWords(testing.allocator, &.{ "--case", "room", "--case", "tower" });
    defer opts.deinit();

    try testing.expectEqualStrings("tower", opts.only.?);
}

test "selecting one case excludes the others" {
    var opts = try parseWords(testing.allocator, &.{ "--case", "pile" });
    defer opts.deinit();

    try testing.expect(opts.selects("pile"));
    try testing.expect(!opts.selects("room"));
}
