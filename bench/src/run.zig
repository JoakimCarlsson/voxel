//! Running one case: build the world, warm it up, measure it, tear it down.
//!
//! # The measured frame
//!
//! Carve what the case asks for, `World.step`, fire the case's queries, pack
//! the scene and draw it. That is the measured part of the runtime's frame at
//! one step per frame, which is what its accumulator does in steady state.
//!
//! # The window
//!
//! `profile.beginRun` opens one measurement window per case, and the per-frame
//! zone totals are differenced into a `Series` as the frames go by, so the run
//! yields a distribution rather than one average. The warmup runs outside the
//! window, so a first collapse or a stack still falling does not colour a
//! steady-state figure.
//!
//! Device timestamps arrive one frame late, so `Gpu.finish` drains the last one
//! before the window closes.
//!
//! # Determinism
//!
//! Carve sites and query directions come from integer lattices seeded by
//! nothing, so two runs of one binary do identical work and only their timings
//! differ.
//!
//! Allocation: the world is built through a counting allocator, so `bytes_peak`
//! describes the world and not the harness around it. `Result` owns its slices.
//! Thread safety: none; `World.useThreads` fans the engine's own phases out.
const std = @import("std");
const v = @import("engine");

const Counting = @import("counting_allocator.zig");
const Distribution = @import("distribution.zig");
const Series = @import("series.zig");
const cases = @import("cases.zig");
const fixtures = @import("fixtures.zig");
const options = @import("options.zig");

const Case = cases.Case;
const Options = options.Options;
const Vec3 = v.math.Vec3;
const World = v.World;
const profile = v.profile;

/// How much of the thing a case holds, at the moment measurement began.
pub const Scale = struct {
    /// Solid voxels across every body.
    voxels: u64 = 0,
    /// Live bodies, static and dynamic together.
    bodies: u32 = 0,
    /// Dynamic bodies among them.
    dynamic: u32 = 0,
    /// Chunks allocated across every body.
    chunks: u32 = 0,
    /// Most bytes the world ever held at once, as the sizes it asked for.
    ///
    /// Includes what `World.init` preallocates for the frame budgets, which is
    /// a fixed floor of hundreds of megabytes and dominates a small scene. It
    /// is the world's cost, not the voxels' alone; read bytes per voxel off the
    /// far end of a capacity ladder, where the voxels dominate the floor. The
    /// renderer's staging buffers are not in this figure.
    bytes_peak: u64 = 0,
};

/// One zone's per-frame times.
pub const ZoneTime = struct {
    zone: profile.Zone,
    ms: Distribution,
};

/// One counter's total over the window.
pub const CounterTotal = struct {
    counter: profile.Counter,
    total: u64,
};

/// How long to run a case for.
///
/// Split out from `Options` because a capacity sweep runs the same case many
/// times over and pays for a shorter ladder rung than a scene report does.
pub const Plan = struct {
    /// Frames measured.
    frames: u32,
    /// Frames run and discarded before the measurement window opens.
    warmup: u32,

    /// The plan a scene case runs under.
    pub fn of(opts: Options, case: Case) Plan {
        return .{ .frames = opts.frames, .warmup = opts.warmupFor(case.warmup) };
    }
};

/// What measuring one case produced.
pub const Result = struct {
    gpa: std.mem.Allocator,
    /// Borrowed from the case table, which outlives every result.
    name: []const u8,
    stresses: []const u8,
    scale: Scale,
    /// Frames measured, after the warmup.
    frames: u32,
    /// Measured timer rate, so a wrong one is visible rather than silently
    /// scaling every figure.
    timer_ghz: f64,
    /// Whether a device was open, which is what tells a missing render zone
    /// from one that cost nothing.
    rendered: bool,
    /// Zones that were entered, in the profiler's declaration order.
    zones: []ZoneTime,
    /// Counters that fired, in the profiler's declaration order.
    counters: []CounterTotal,
    /// The profiler's ratios for this window, captured here because the next
    /// case overwrites the accumulator they are computed from.
    ///
    /// Every one of them is a function of `zones` and `counters`, so a recorded
    /// run carries the inputs and this block is regenerated for the reader.
    derived: []profile.Derived,

    pub fn deinit(self: *Result) void {
        self.gpa.free(self.zones);
        self.gpa.free(self.counters);
        self.gpa.free(self.derived);
        self.* = undefined;
    }

    /// The frame distribution, which is the headline figure.
    pub fn frame(self: Result) Distribution {
        return self.zoneTime(.frame);
    }

    /// One zone's times, or an unmeasured distribution when it never fired.
    pub fn zoneTime(self: Result, z: profile.Zone) Distribution {
        for (self.zones) |entry| {
            if (entry.zone == z) return entry.ms;
        }
        return .{};
    }

    /// One counter's total, or zero when it never fired.
    pub fn counter(self: Result, c: profile.Counter) u64 {
        for (self.counters) |entry| {
            if (entry.counter == c) return entry.total;
        }
        return 0;
    }
};

/// Build `case`, run it, and hand back what it cost.
///
///   io:   task runner the simulation's parallel phases fan out over
///   plan: frames to warm up and frames to measure
///   gpu:  an open device, or null to measure the simulation alone
///
/// The world is built, warmed outside the measurement window, then measured. A
/// device error during the run is returned rather than absorbed: half-rendered
/// figures would be worse than none.
///
/// Errors: `error.OutOfMemory`, whatever `case.build` and `World.step` return,
/// and `error.VulkanCall` from the renderer.
pub fn measure(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    case: Case,
    plan: Plan,
    gpu: ?*v.Gpu,
) !Result {
    var counting: Counting = .init(gpa);
    var world = try World.init(counting.allocator());
    defer world.deinit();
    try world.useThreads(io, World.workerCount(opts.threads));
    try case.build(&world, case.scale);

    var scene = try v.Scene.init(gpa);
    defer scene.deinit();

    var view = viewOf(case, opts);
    var site: u32 = 0;

    for (0..plan.warmup) |_| try frame(&world, &scene, case, &view, gpu, &site);
    if (gpu) |device| device.finish();

    var series = try Series.init(gpa, plan.frames);
    defer series.deinit();

    counting.resetPeak();
    profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    series.rebase(profile.acc.zone_ticks);

    for (0..plan.frames) |_| {
        const zone = profile.begin(.frame);
        try frame(&world, &scene, case, &view, gpu, &site);
        zone.end();
        series.record(profile.acc.zone_ticks);
    }

    if (gpu) |device| device.finish();
    profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);

    const ns_per_tick = profile.nsPerTickOf(&profile.acc);
    return .{
        .gpa = gpa,
        .name = case.name,
        .stresses = case.stresses,
        .scale = .{
            .voxels = fixtures.voxelCount(&world),
            .bodies = fixtures.bodyCount(&world),
            .dynamic = world.dynamicCount(),
            .chunks = fixtures.chunkCount(&world),
            .bytes_peak = counting.peak,
        },
        .frames = series.frames,
        .timer_ghz = if (ns_per_tick > 0) 1.0 / ns_per_tick else 0,
        .rendered = gpu != null,
        .zones = try collectZones(gpa, &series, ns_per_tick),
        .counters = try collectCounters(gpa),
        .derived = try collectDerived(gpa),
    };
}

/// The profiler's ratios for the window that just closed.
///
/// Errors: `error.OutOfMemory`.
fn collectDerived(gpa: std.mem.Allocator) ![]profile.Derived {
    var out: std.ArrayList(profile.Derived) = .empty;
    errdefer out.deinit(gpa);
    try profile.derivedOf(&profile.acc, &out, gpa);
    return out.toOwnedSlice(gpa);
}

/// One frame of the measured loop.
///
/// Errors: `error.OutOfMemory`, whatever `World.step` returns, and
/// `error.VulkanCall` from the renderer.
fn frame(
    world: *World,
    scene: *v.Scene,
    case: Case,
    view: *v.view.View,
    gpu: ?*v.Gpu,
    site: *u32,
) !void {
    carve(world, case, site);
    _ = try world.step();
    fireQueries(world, case);
    if (gpu) |device| {
        _ = try scene.update(world);
        _ = try device.draw(scene, &.{view.*}, null);
    }
}

/// Carve this frame's spheres, advancing the lattice by one site each.
fn carve(world: *World, case: Case, site: *u32) void {
    for (0..case.carves) |_| {
        const column = site.* % case.carve_row;
        const row = site.* / case.carve_row;
        site.* += 1;
        _ = world.carveSphere(Vec3.init(
            case.carve_origin.x + @as(f32, @floatFromInt(column)) * case.carve_pitch,
            case.carve_origin.y + @as(f32, @floatFromInt(row)) * case.carve_pitch,
            case.carve_origin.z,
        ), case.carve_radius);
    }
}

/// Fire the case's fan of CPU raycasts and discard what they found.
///
/// The directions come from an integer lattice around the line from the eye to
/// what it looks at, so the same rays are cast every frame. The profiler is
/// what records their cost.
fn fireQueries(world: *World, case: Case) void {
    if (case.queries == 0) return;

    const side: u32 = 16;
    const spread: f32 = 0.35;
    const origin = case.eye.from;
    const basis = case.eye.camera().basis();

    for (0..case.queries) |i| {
        const index: u32 = @intCast(i);
        const x = lattice(index % side, side) * spread;
        const y = lattice(index / side % side, side) * spread;
        const dir = basis.forward
            .add(basis.right.scale(x))
            .add(basis.up.scale(y))
            .normalize();
        _ = world.raycast(.{ .origin = origin, .dir = dir, .max_distance = 100 }, .{});
    }
}

/// `index` of `side` mapped onto -1 to 1.
fn lattice(index: u32, side: u32) f32 {
    if (side < 2) return 0;
    const t = @as(f32, @floatFromInt(index)) / @as(f32, @floatFromInt(side - 1));
    return t * 2.0 - 1.0;
}

/// The one view a measured frame submits.
fn viewOf(case: Case, opts: Options) v.view.View {
    return .{
        .camera = case.eye.camera(),
        .width = opts.render_width,
        .height = opts.render_height,
    };
}

/// The zones that were entered, in the profiler's declaration order.
///
/// A zone nothing entered is left out rather than reported as zero, so an
/// absent row means "did not run" and a zero means "ran and cost nothing".
///
/// Errors: `error.OutOfMemory`.
fn collectZones(gpa: std.mem.Allocator, series: *const Series, ns_per_tick: f64) ![]ZoneTime {
    var out: std.ArrayList(ZoneTime) = .empty;
    errdefer out.deinit(gpa);

    for (0..profile.Zone.count) |i| {
        const z: profile.Zone = @enumFromInt(i);
        const ms = try series.distribution(gpa, z, ns_per_tick);
        if (!ms.measured()) continue;
        try out.append(gpa, .{ .zone = z, .ms = ms });
    }
    return out.toOwnedSlice(gpa);
}

/// The counters that fired over the closed window, in declaration order.
///
/// Errors: `error.OutOfMemory`.
fn collectCounters(gpa: std.mem.Allocator) ![]CounterTotal {
    var out: std.ArrayList(CounterTotal) = .empty;
    errdefer out.deinit(gpa);

    for (0..profile.Counter.count) |i| {
        const c: profile.Counter = @enumFromInt(i);
        const total = profile.get(c);
        if (total == 0) continue;
        try out.append(gpa, .{ .counter = c, .total = total });
    }
    return out.toOwnedSlice(gpa);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A builder for a case whose world a test builds for itself.
fn buildNothing(world: *World, scale: u32) !void {
    _ = world;
    _ = scale;
}

test "a lattice spans minus one to one and centres on zero" {
    try testing.expectApproxEqAbs(@as(f32, -1), lattice(0, 5), 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 0), lattice(2, 5), 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 1), lattice(4, 5), 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 0), lattice(0, 1), 1e-6);
}

test "carving walks a lattice rather than cutting the same hole twice" {
    var world = try World.init(testing.allocator);
    defer world.deinit();
    _ = try fixtures.building(&world, 40);

    const case: Case = .{
        .name = "t",
        .stresses = "t",
        .build = buildNothing,
        .scale = 40,
        .eye = .{ .from = .zero, .at = .zero },
        .carves = 1,
        .carve_origin = Vec3.init(0.15, 0.5, 0.15),
        .carve_row = 8,
    };

    var site: u32 = 0;
    const whole = fixtures.voxelCount(&world);
    carve(&world, case, &site);
    const after_first = fixtures.voxelCount(&world);
    carve(&world, case, &site);
    const after_second = fixtures.voxelCount(&world);

    try testing.expectEqual(@as(u32, 2), site);
    try testing.expect(after_first < whole);
    try testing.expect(after_second < after_first);
}

test "a case with no carves leaves the world alone" {
    var world = try World.init(testing.allocator);
    defer world.deinit();
    _ = try fixtures.building(&world, 24);

    const case: Case = .{
        .name = "t",
        .stresses = "t",
        .build = buildNothing,
        .scale = 24,
        .eye = .{ .from = .zero, .at = .zero },
    };

    var site: u32 = 0;
    const whole = fixtures.voxelCount(&world);
    carve(&world, case, &site);

    try testing.expectEqual(@as(u32, 0), site);
    try testing.expectEqual(whole, fixtures.voxelCount(&world));
}

test "queries are fired at the geometry the case looks at" {
    var world = try World.init(testing.allocator);
    defer world.deinit();
    _ = try fixtures.solidCube(&world, 16);

    const case: Case = .{
        .name = "t",
        .stresses = "t",
        .build = buildNothing,
        .scale = 16,
        .eye = .{ .from = Vec3.init(6, 3, 6), .at = Vec3.init(0.8, 0.8, 0.8) },
        .queries = 16,
    };

    _ = try world.step();
    profile.beginRun(0);
    fireQueries(&world, case);
    profile.endRun(1_000_000);

    try testing.expectEqual(@as(u64, 16), profile.get(.queries));
    try testing.expect(profile.get(.query_rays) >= 16);
}

test "a result reports zero for a zone and a counter it never saw" {
    var result: Result = .{
        .gpa = testing.allocator,
        .name = "t",
        .stresses = "t",
        .scale = .{},
        .frames = 0,
        .timer_ghz = 0,
        .rendered = false,
        .zones = try testing.allocator.alloc(ZoneTime, 0),
        .counters = try testing.allocator.alloc(CounterTotal, 0),
        .derived = try testing.allocator.alloc(profile.Derived, 0),
    };
    defer result.deinit();

    try testing.expect(!result.frame().measured());
    try testing.expectEqual(@as(u64, 0), result.counter(.contacts));
}

test "a scene plan takes its warmup from the case and its frames from the options" {
    var opts = try options.parseWords(testing.allocator, &.{ "--frames", "42" });
    defer opts.deinit();

    const case: Case = .{
        .name = "t",
        .stresses = "t",
        .build = buildNothing,
        .scale = 1,
        .eye = .{ .from = .zero, .at = .zero },
        .warmup = 7,
    };

    const plan = Plan.of(opts, case);
    try testing.expectEqual(@as(u32, 42), plan.frames);
    try testing.expectEqual(@as(u32, 7), plan.warmup);
}

test "the measured loop compiles against a device no test can open" {
    _ = &measure;
    _ = &frame;
}
