//! Zone timers and event counters, plus the reporting that renders them.
//!
//! # Usage
//!
//! Bracket a measurement window with `beginRun` and `endRun`, both taking a
//! nanosecond timestamp from `std.Io.Timestamp`. Inside it:
//!
//!     const zone = profile.begin(.render);
//!     defer zone.end();
//!     profile.count(.pixels, n);
//!     profile.countFine(.dda_steps, 1);
//!
//! Then `report` or `reportJson` for output, or `derived` for the ratios alone.
//! An interactive loop calls `roll` instead of `endRun`, which closes the window
//! into `snapshot` and opens a new one, so a display can read stable numbers.
//!
//! # Two tiers
//!
//! `count` is always compiled in; there are at most a few hundred calls a frame.
//! `countFine` sits inside per-voxel loops and compiles to nothing unless the
//! build sets `-Dprofile=true`, which `fine` reports. Code reading a fine
//! counter must handle it being zero.
//!
//! # Output
//!
//! The formatters live in `core/profile/report.zig` and are re-exported here, so
//! a caller needs only this module. They are pure functions of an
//! `Accumulators`, which is what lets a snapshot be rendered as readily as the
//! live window.
//!
//! # Timing
//!
//! Zone times come from the CPU timestamp counter, so a call site needs no
//! `std.Io` handle. Ticks are converted using the measured wall-clock duration
//! of the window itself, so the rate is exact for the interval reported and no
//! calibration step is needed. `nsPerTick` returns 0 where there is no timer, in
//! which case zone times read 0 and counters still work.
//!
//! # Thread safety
//!
//! Counters are thread-local and merged into the shared accumulator by
//! `flushThread`, which a worker must call before it exits. Zones are
//! main-thread only: they measure phases, and a phase is entered by the thread
//! that owns the frame.
const std = @import("std");
const builtin = @import("builtin");
const options = @import("build_options");

/// Whether the fine-grained per-voxel counters are compiled in.
pub const fine = options.profile;

/// A timed region. Report order follows declaration order, so keeping these
/// roughly chronological makes the output readable top to bottom.
pub const Zone = enum {
    /// The whole frame, opened by the application loop.
    ///
    /// Every other zone must nest inside this one, or the report's "% frame"
    /// column is meaningless.
    frame,
    /// Everything `World.step` does.
    simulate,

    // World phases, in the order `World.step` runs them.
    collapse,
    /// The load solve at the top of the collapse phase; see `voxel/stress.zig`.
    stress,
    label,
    refresh,
    mass,
    surface,
    /// Building the BVH over body boxes. Entered by `World` before contact
    /// generation, and by `render/Scene.zig` when it packs a frame.
    bvh,
    broadphase,
    narrowphase,
    /// Coalescing the per-voxel contacts into manifolds; see
    /// `physics/contacts.zig`.
    reduce,
    islands,
    solve,
    sleep,
    /// Fracturing what a collision overloaded; see `World`'s impact phase.
    impact,
    /// Merging sleeping rubble and settling it back to static geometry.
    debris,
    /// One CPU spatial query, from `physics/query.zig`. Outside `simulate`: a
    /// query is not legal inside a step.
    query,

    // Output.
    render,
    present,

    pub const count = @typeInfo(Zone).@"enum".fields.len;
};

/// A counted event. `frames` is special: per-frame figures divide by it, so
/// exactly one `count(.frames, 1)` per frame is required for them to mean
/// anything.
pub const Counter = enum {
    frames,

    // Rendering.
    pixels,
    /// GPU nanoseconds between the timestamps bracketing the render passes.
    ///
    /// A duration in a counter rather than a zone, because zone times come from
    /// the CPU timestamp counter and this one comes from the device's. Read it
    /// through the `gpu_render_ms` ratio, which divides by frames.
    gpu_render_ns,
    rays_primary,
    rays_shadow,
    dda_steps,
    chunk_lookups,
    aabb_tests,

    // CPU spatial queries. See `physics/query.zig`.
    /// Queries of any kind.
    queries,
    /// Queries that cast one ray or sweep: `raycast`, `raycastAll`, `sweep`.
    /// Also counted in `queries`.
    query_rays,
    /// Boxes the query broadphase tested, node boxes included. Read it through
    /// `query_aabb_tests_per_ray`.
    query_aabb_tests,
    /// Voxel steps taken inside a body by a `.voxel` precision query. Zero for
    /// a `.body` precision one.
    query_dda_steps,
    /// Results a multi-hit query had no room for. Not an error; see AGENTS.md
    /// invariant 4.
    query_results_dropped,

    // Grid queries.
    grid_bounds_scans,
    /// Grid rows touched by `Grid.bounds`. Must stay at 0 per ray.
    grid_rows_scanned,

    // World.
    bodies,
    bodies_dynamic,
    bodies_awake,

    // Entities.
    /// Entities `Entities.create` refused because `config.budget.entities` was
    /// full. Non-zero means a scene wanted more entities than the budget holds.
    entities_dropped,

    // Spatial index. See `physics/Bvh.zig`.
    /// Trees built, across every consumer.
    bvh_builds,
    /// Nodes summed over every build. Read it through `bvh_nodes_per_build`.
    bvh_nodes,
    /// Tree depth summed over every build. Read it through
    /// `bvh_depth_per_build`.
    bvh_depth,
    /// Builds that filled `config.budget.bvh_nodes` or reached
    /// `Bvh.max_depth` and emitted an oversized leaf. Not an error; see
    /// AGENTS.md invariant 4.
    bvh_overflows,

    // Physics.
    /// Boxes the contact broadphase tested, node boxes included. Read it
    /// through `broadphase_aabb_tests_per_body`.
    broadphase_aabb_tests,
    /// Body pairs the broadphase handed the narrowphase.
    broadphase_candidates,
    /// Contacts generation produced, before reduction.
    contacts_raw,
    /// Contact points reduction handed the solver.
    contacts,
    contacts_dropped,
    contacts_warm_started,
    /// Contact manifolds reduction produced. Read `contacts` through
    /// `points_per_manifold` against it.
    manifolds,
    /// Points of a plane group small enough to keep whole, which reduction
    /// could not shrink.
    contacts_unreduced,
    /// Plane groups `contacts.reduce` dropped, for the manifold budget or for
    /// having had every one of their points dropped. Not an error; see
    /// AGENTS.md invariant 4.
    manifolds_dropped,
    /// Manifold points dropped for exceeding `config.budget.manifold_points`.
    /// Not an error; see AGENTS.md invariant 4.
    manifold_points_dropped,
    solver_impulses,
    /// Islands the contact graph split into. One island is one solver task.
    islands,
    /// Contacts in the frame's largest island, the part of the solve that no
    /// number of threads can split.
    island_contacts_max,

    // Destruction.
    carved_voxels,
    /// Bodies the collapse phase's load solve ran on. A dirty body with no
    /// anchored voxel is not one of them; see `voxel/stress.zig`.
    stress_bodies,
    /// Bodies that solve left alone for holding more solid voxels than
    /// `config.budget.stress_voxels`. Not an error; see AGENTS.md invariant 4.
    stress_bodies_skipped,
    /// Voxels that solve walked, summed over the bodies it ran on.
    stress_voxels_examined,
    /// Voxels that solve removed for carrying more than their material's
    /// strength under the body's own weight.
    stress_failures,

    /// Bodies the impact phase's load solve ran on, one per body per collision
    /// hard enough to pass `config.impact_gravities`.
    impact_bodies,
    /// Bodies that solve left alone for holding more solid voxels than
    /// `config.budget.stress_voxels`. Not an error; see AGENTS.md invariant 4.
    impact_bodies_skipped,
    /// Voxels that solve walked, summed over the bodies it ran on.
    impact_voxels_examined,
    /// Voxels that solve removed for carrying more than their material's
    /// strength while a collision arrested the body.
    impact_failures,
    /// Impacts left for a later frame because `config.budget.impact_bodies` was
    /// reached. Not an error; see AGENTS.md invariant 4.
    impact_bodies_deferred,
    labeled_voxels,
    components,
    splits,
    fragments,
    dust_voxels,
    /// Dynamic bodies converted back to static geometry by the debris phase.
    bodies_settled,
    /// Bodies absorbed into a neighbour by the debris phase and destroyed.
    bodies_merged,

    /// Debug line segments dropped by a full `config.budget.debug_lines`.
    debug_lines_dropped,

    pub const count = @typeInfo(Counter).@"enum".fields.len;
};

/// Raw CPU timestamp counter, or 0 on architectures without one.
///
/// Monotonic per core, and unitless: convert with `nsPerTick`.
pub inline fn ticks() u64 {
    if (builtin.cpu.arch == .x86_64) {
        var lo: u32 = undefined;
        var hi: u32 = undefined;
        asm volatile ("rdtsc"
            : [lo] "={eax}" (lo),
              [hi] "={edx}" (hi),
        );
        return (@as(u64, hi) << 32) | @as(u64, lo);
    }
    return 0;
}

/// One measurement window's totals.
pub const Accumulators = struct {
    /// Ticks accumulated per zone. Convert with `nsPerTickOf`.
    zone_ticks: [Zone.count]u64 = @splat(0),
    /// Times each zone was entered.
    zone_calls: [Zone.count]u64 = @splat(0),
    /// Current nesting depth per zone, so a recursively entered zone is counted
    /// once rather than once per level.
    zone_depth: [Zone.count]u16 = @splat(0),
    /// Event totals, indexed by `Counter`.
    counters: [Counter.count]u64 = @splat(0),

    /// Wall-clock nanoseconds at `beginRun`.
    run_start_ns: i96 = 0,
    /// Tick reading at `beginRun`.
    run_start_ticks: u64 = 0,
    /// Wall-clock nanoseconds spanned by the window, set by `endRun`.
    run_ns: i96 = 0,
    /// Ticks spanned by the window, set by `endRun`.
    run_ticks: u64 = 0,

    pub fn reset(self: *Accumulators) void {
        self.* = .{};
    }
};

/// The live measurement window. There is one profiler per process.
pub var acc: Accumulators = .{};

/// Whether measurement is running. False makes `begin`, `count` and
/// `countFine` cost one branch and nothing else.
pub var enabled: bool = false;

/// Start a measurement window, discarding any previous totals.
///
///   now_ns: current wall-clock nanoseconds, from `std.Io.Timestamp`
pub fn beginRun(now_ns: i96) void {
    acc.reset();
    discardThread();
    enabled = true;
    acc.run_start_ns = now_ns;
    acc.run_start_ticks = ticks();
}

/// End the measurement window and finalise the tick-to-nanosecond conversion.
///
/// Flushes the calling thread's pending counters. Worker threads must have
/// flushed their own already, via `flushThread`.
pub fn endRun(now_ns: i96) void {
    flushThread();
    acc.run_ticks = ticks() -% acc.run_start_ticks;
    acc.run_ns = now_ns - acc.run_start_ns;
    enabled = false;
}

/// The most recently completed window, published by `roll`.
///
/// Lets a display read finished totals while the next window fills, instead of
/// numbers that change mid-frame.
pub var snapshot: Accumulators = .{};

/// Close the current window into `snapshot` and immediately start a new one.
pub fn roll(now_ns: i96) void {
    endRun(now_ns);
    snapshot = acc;
    beginRun(now_ns);
}

/// Nanoseconds per tick for a window, or 0 when it has no usable timing.
pub fn nsPerTickOf(a: *const Accumulators) f64 {
    if (a.run_ticks == 0 or a.run_ns <= 0) return 0;
    return @as(f64, @floatFromInt(a.run_ns)) / @as(f64, @floatFromInt(a.run_ticks));
}

pub fn nsPerTick() f64 {
    return nsPerTickOf(&acc);
}

pub const Scope = struct {
    zone: Zone,
    start: u64,

    pub fn end(self: Scope) void {
        if (!enabled) return;
        const i = @intFromEnum(self.zone);
        acc.zone_depth[i] -= 1;
        if (acc.zone_depth[i] == 0) {
            acc.zone_ticks[i] +%= ticks() -% self.start;
        }
    }
};

/// Enter a zone. Pair with `Scope.end`, normally via `defer`.
///
/// Zones may nest, including re-entering the same zone; only the outermost span
/// contributes time.
pub inline fn begin(zone: Zone) Scope {
    if (!enabled) return .{ .zone = zone, .start = 0 };
    const i = @intFromEnum(zone);
    acc.zone_calls[i] += 1;
    acc.zone_depth[i] += 1;
    return .{ .zone = zone, .start = ticks() };
}

/// Counters accumulate per thread and are merged at a barrier.
///
/// The render fans out across worker threads, so a shared counter would either
/// race or need an atomic per DDA step -- and the DDA step is the innermost loop
/// in the engine. Thread-local accumulation costs a few instructions and the
/// merge happens once per band.
threadlocal var tls_counters: [Counter.count]u64 = @splat(0);

pub inline fn count(c: Counter, n: u64) void {
    if (!enabled) return;
    tls_counters[@intFromEnum(c)] += n;
}

/// Merge the calling thread's pending counters into the shared accumulator and
/// zero them.
///
/// Every worker thread must call this before it exits, or its counts are lost.
/// Safe to call when measurement is stopped.
pub fn flushThread() void {
    for (&tls_counters, 0..) |*v, i| {
        if (v.* == 0) continue;
        _ = @atomicRmw(u64, &acc.counters[i], .Add, v.*, .monotonic);
        v.* = 0;
    }
}

/// Add to a counter, but only in a build with `-Dprofile=true`.
///
/// For call sites inside per-voxel loops. Compiles to nothing otherwise, so the
/// hot path is identical to an uninstrumented build.
pub inline fn countFine(c: Counter, n: u64) void {
    if (comptime !fine) return;
    count(c, n);
}

pub fn getOf(a: *const Accumulators, c: Counter) u64 {
    return a.counters[@intFromEnum(c)];
}

/// Drop the calling thread's pending counters without merging them, so values
/// from before a window cannot leak into it.
pub fn discardThread() void {
    tls_counters = @splat(0);
}

pub fn get(c: Counter) u64 {
    return getOf(&acc, c);
}

pub fn zoneMsOf(a: *const Accumulators, z: Zone) f64 {
    const ns = @as(f64, @floatFromInt(a.zone_ticks[@intFromEnum(z)])) * nsPerTickOf(a);
    return ns / 1e6;
}

pub fn zoneMs(z: Zone) f64 {
    return zoneMsOf(&acc, z);
}

pub fn framesOf(a: *const Accumulators) u64 {
    return @max(getOf(a, .frames), 1);
}

pub fn frames() u64 {
    return framesOf(&acc);
}

/// `a / b`, or 0 when `b` is 0, for turning two counter totals into a rate.
pub fn ratio(a: u64, b: u64) f64 {
    if (b == 0) return 0;
    return @as(f64, @floatFromInt(a)) / @as(f64, @floatFromInt(b));
}

// -- reporting ---------------------------------------------------------------

/// Text, JSON and derived-ratio formatting. See `core/profile/report.zig`.
pub const report_fmt = @import("profile/report.zig");

pub const Derived = report_fmt.Derived;
pub const derivedOf = report_fmt.derivedOf;
pub const derived = report_fmt.derived;
pub const reportOf = report_fmt.reportOf;
pub const report = report_fmt.report;
pub const reportJsonOf = report_fmt.reportJsonOf;
pub const reportJson = report_fmt.reportJson;

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test {
    _ = report_fmt;
}

test "zones accumulate only while enabled" {
    acc.reset();
    enabled = false;
    {
        const z = begin(.render);
        z.end();
    }
    try testing.expectEqual(@as(u64, 0), acc.zone_calls[@intFromEnum(Zone.render)]);

    beginRun(0);
    {
        const z = begin(.render);
        z.end();
    }
    endRun(1_000_000);
    try testing.expectEqual(@as(u64, 1), acc.zone_calls[@intFromEnum(Zone.render)]);
}

test "nested zones are not double counted" {
    beginRun(0);
    {
        const outer = begin(.solve);
        {
            const inner = begin(.solve);
            inner.end();
        }
        outer.end();
    }
    endRun(1_000_000);

    try testing.expectEqual(@as(u64, 2), acc.zone_calls[@intFromEnum(Zone.solve)]);
    try testing.expectEqual(@as(u16, 0), acc.zone_depth[@intFromEnum(Zone.solve)]);
}

test "counters and ratios" {
    beginRun(0);
    count(.frames, 10);
    count(.pixels, 1000);
    count(.rays_primary, 1000);
    count(.rays_shadow, 500);
    endRun(1_000_000);

    try testing.expectEqual(@as(u64, 10), get(.frames));
    try testing.expectApproxEqAbs(@as(f64, 1.5), ratio(
        get(.rays_primary) + get(.rays_shadow),
        get(.pixels),
    ), 1e-9);
}
