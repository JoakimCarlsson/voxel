//! Zone timers, event counters and derived ratios.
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
//! # Derived ratios
//!
//! `derived` computes quantities that localise a cost rather than just sizing
//! it: cost per ray, steps per ray, lookups per step. Each carries a `hint`
//! describing what a bad value means, so output is interpretable without the
//! source at hand. Adding a counter that makes a ratio meaningful should come
//! with the ratio.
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
    label,
    refresh,
    mass,
    surface,
    broadphase,
    narrowphase,
    islands,
    solve,
    sleep,
    /// Debris lifecycle: merging sleeping rubble, settling it back to static.
    debris,

    // Output.
    mesh,
    render,
    shade,
    shadow,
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

    // Grid queries.
    grid_bounds_scans,
    /// Grid rows touched by `Grid.bounds`. Must stay at 0 per ray.
    grid_rows_scanned,

    // World.
    bodies,
    bodies_dynamic,
    bodies_awake,

    // Physics.
    contacts,
    contacts_dropped,
    contacts_warm_started,
    solver_impulses,
    /// Islands the contact graph split into. One island is one solver task.
    islands,
    /// Contacts in the frame's largest island, the part of the solve that no
    /// number of threads can split.
    island_contacts_max,

    // Destruction.
    carved_voxels,
    labeled_voxels,
    components,
    splits,
    fragments,
    dust_voxels,
    /// Dynamic bodies converted back to static geometry by the debris phase.
    bodies_settled,
    /// Bodies absorbed into a neighbour by the debris phase and destroyed.
    bodies_merged,

    // Meshing.
    mesh_quads,
    mesh_faces,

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

// -- reporting ---------------------------------------------------------------

/// A ratio computed from counters and zone times.
pub const Derived = struct {
    /// Stable identifier, also the JSON key. Do not rename casually: reports are
    /// diffed across runs.
    name: []const u8,
    value: f64,
    /// Unit of `value`, for display.
    unit: []const u8,
    /// One line on how to read the number and what a bad value implies.
    hint: []const u8,
};

fn ratio(a: u64, b: u64) f64 {
    if (b == 0) return 0;
    return @as(f64, @floatFromInt(a)) / @as(f64, @floatFromInt(b));
}

/// Append the ratios that are meaningful for a window to `out`.
///
/// Metrics whose inputs were never counted are omitted rather than reported as
/// zero, so an absent row means "not measured" and a zero means "measured zero".
///
/// Errors: `error.OutOfMemory`.
pub fn derivedOf(
    a: *const Accumulators,
    out: *std.ArrayList(Derived),
    gpa: std.mem.Allocator,
) !void {
    const f = framesOf(a);
    const rays = getOf(a, .rays_primary) + getOf(a, .rays_shadow);

    const gpu_ns = getOf(a, .gpu_render_ns);
    const render_ms = if (gpu_ns > 0)
        @as(f64, @floatFromInt(gpu_ns)) / 1e6
    else
        zoneMsOf(a, .render);

    try out.append(gpa, .{
        .name = "frame_ms",
        .value = zoneMsOf(a, .frame) / @as(f64, @floatFromInt(f)),
        .unit = "ms",
        .hint = "total per frame; 16.7 is 60 fps",
    });
    try out.append(gpa, .{
        .name = "fps",
        .value = if (zoneMsOf(a, .frame) > 0) 1000.0 * @as(f64, @floatFromInt(f)) / zoneMsOf(a, .frame) else 0,
        .unit = "fps",
        .hint = "derived from frame_ms",
    });

    if (gpu_ns > 0) {
        try out.append(gpa, .{
            .name = "gpu_render_ms",
            .value = render_ms / @as(f64, @floatFromInt(f)),
            .unit = "ms",
            .hint = "device time in the render passes; compare against frame_ms to see whether the CPU or the GPU is the limit",
        });
    }

    if (getOf(a, .rays_primary) > 0) {
        try out.append(gpa, .{
            .name = "rays_per_pixel",
            .value = ratio(rays, getOf(a, .pixels)),
            .unit = "rays",
            .hint = "primary + shadow; >2 means extra shading rays",
        });
        try out.append(gpa, .{
            .name = "dda_steps_per_ray",
            .value = ratio(getOf(a, .dda_steps), rays),
            .unit = "steps",
            .hint = "high means rays cross empty space one voxel at a time; wants empty-space skipping",
        });
        try out.append(gpa, .{
            .name = "ns_per_ray",
            .value = if (rays > 0) render_ms * 1e6 / @as(f64, @floatFromInt(rays)) else 0,
            .unit = "ns",
            .hint = "read this instead of ns_per_dda_step when dda_steps_per_ray is low: the cost is then per-ray setup, not traversal",
        });
        try out.append(gpa, .{
            .name = "ns_per_dda_step",
            .value = if (getOf(a, .dda_steps) > 0)
                render_ms * 1e6 / @as(f64, @floatFromInt(getOf(a, .dda_steps)))
            else
                0,
            .unit = "ns",
            .hint = "cost of one step; high means the per-step work is the problem, not the step count",
        });
        try out.append(gpa, .{
            .name = "chunk_lookups_per_dda_step",
            .value = ratio(getOf(a, .chunk_lookups), getOf(a, .dda_steps)),
            .unit = "lookups",
            .hint = "1.0 means a hash lookup every step; should approach 1/chunk_dim with a cached chunk pointer",
        });
        try out.append(gpa, .{
            .name = "grid_rows_scanned_per_ray",
            .value = ratio(getOf(a, .grid_rows_scanned), rays),
            .unit = "rows",
            .hint = "a CPU counter, so a non-zero value is `Body.refresh` rebuilding a bounds cache, not the raymarcher; it climbing with ray count is what would mean a full-grid scan per ray",
        });
        try out.append(gpa, .{
            .name = "aabb_tests_per_ray",
            .value = ratio(getOf(a, .aabb_tests), rays),
            .unit = "tests",
            .hint = "equals body count without a spatial index for rays",
        });
    }

    if (getOf(a, .contacts) > 0) {
        try out.append(gpa, .{
            .name = "contacts_per_frame",
            .value = ratio(getOf(a, .contacts), f),
            .unit = "contacts",
            .hint = "solver cost scales with this times substeps",
        });
        try out.append(gpa, .{
            .name = "warm_start_hit_rate",
            .value = ratio(getOf(a, .contacts_warm_started), getOf(a, .contacts)),
            .unit = "fraction",
            .hint = "low on a settled scene means the contact set is flickering; bodies will not sleep",
        });
        try out.append(gpa, .{
            .name = "largest_island_fraction",
            .value = ratio(getOf(a, .island_contacts_max), getOf(a, .contacts)),
            .unit = "fraction",
            .hint = "share of the solve stuck in one island; near 1 means threading the solve cannot help",
        });
        try out.append(gpa, .{
            .name = "contacts_per_island",
            .value = ratio(getOf(a, .contacts), getOf(a, .islands)),
            .unit = "contacts",
            .hint = "average solver task size; a few contacts each means task overhead dominates",
        });
        try out.append(gpa, .{
            .name = "us_per_contact",
            .value = if (getOf(a, .contacts) > 0)
                (zoneMsOf(a, .solve) + zoneMsOf(a, .narrowphase)) * 1000.0 /
                    @as(f64, @floatFromInt(getOf(a, .contacts)))
            else
                0,
            .unit = "us",
            .hint = "narrowphase + solve divided by contacts",
        });
    }

    if (getOf(a, .bodies) > 0) {
        try out.append(gpa, .{
            .name = "awake_fraction",
            .value = ratio(getOf(a, .bodies_awake), getOf(a, .bodies_dynamic)),
            .unit = "fraction",
            .hint = "should fall towards 0 as a scene settles; stuck at 1 means sleeping is broken",
        });
    }

    if (getOf(a, .mesh_quads) > 0) {
        try out.append(gpa, .{
            .name = "mesh_merge_ratio",
            .value = ratio(getOf(a, .mesh_faces), getOf(a, .mesh_quads)),
            .unit = "faces/quad",
            .hint = "greedy meshing effectiveness; 1.0 means no merging happened",
        });
    }
    if (!fine) {
        try out.append(gpa, .{
            .name = "fine_counters",
            .value = 0,
            .unit = "bool",
            .hint = "per-voxel counters are compiled out; rebuild with -Dprofile=true for dda_steps and chunk_lookups",
        });
    }
}

/// `derivedOf` for the live window.
pub fn derived(out: *std.ArrayList(Derived), gpa: std.mem.Allocator) !void {
    return derivedOf(&acc, out, gpa);
}

/// Append a human-readable report to `out`: zones, counters, then ratios.
///
/// Includes the measured timer rate and the window's wall-clock duration, so a
/// wrong tick rate is visible instead of silently scaling every figure.
///
/// Errors: `error.OutOfMemory`.
pub fn reportOf(a: *const Accumulators, gpa: std.mem.Allocator, out: *std.ArrayList(u8)) !void {
    const f = framesOf(a);
    const total = zoneMsOf(a, .frame);

    try out.print(gpa, "profile: {d} frames, {d:.2} ms total", .{ f, total });
    if (nsPerTickOf(a) == 0) {
        try out.appendSlice(gpa, "  (no timer on this architecture)");
    } else {
        try out.print(gpa, "  [timer {d:.3} GHz, wall {d:.1} ms]", .{
            1.0 / nsPerTickOf(a),
            @as(f64, @floatFromInt(a.run_ns)) / 1e6,
        });
    }
    try out.appendSlice(gpa, "\n\nzones\n");
    try out.print(gpa, "  {s:<14} {s:>9} {s:>9} {s:>7} {s:>10}\n", .{
        "zone", "ms/frame", "total ms", "% frame", "calls/frame",
    });

    for (std.enums.values(Zone)) |z| {
        const calls = a.zone_calls[@intFromEnum(z)];
        if (calls == 0) continue;
        const ms = zoneMs(z);
        try out.print(gpa, "  {s:<14} {d:>9.3} {d:>9.2} {d:>6.1}% {d:>10.1}\n", .{
            @tagName(z),
            ms / @as(f64, @floatFromInt(f)),
            ms,
            if (total > 0) 100.0 * ms / total else 0,
            ratio(calls, f),
        });
    }

    try out.appendSlice(gpa, "\ncounters (per frame)\n");
    for (std.enums.values(Counter)) |c| {
        if (c == .frames) continue;
        const n = get(c);
        if (n == 0) continue;
        try out.print(gpa, "  {s:<24} {d:>14.1}  (total {d})\n", .{
            @tagName(c), ratio(n, f), n,
        });
    }

    var d: std.ArrayList(Derived) = .empty;
    defer d.deinit(gpa);
    try derivedOf(a, &d, gpa);

    try out.appendSlice(gpa, "\nderived\n");
    for (d.items) |item| {
        try out.print(gpa, "  {s:<28} {d:>12.3} {s:<9} {s}\n", .{
            item.name, item.value, item.unit, item.hint,
        });
    }
}

/// `reportOf` for the live window.
pub fn report(gpa: std.mem.Allocator, out: *std.ArrayList(u8)) !void {
    return reportOf(&acc, gpa, out);
}

/// Append the same report to `out` as a single JSON object, terminated by a
/// newline.
///
/// Keys are stable so two runs can be diffed. Shape:
/// `{frames, total_ms, wall_ms, timer_ghz, fine_counters, zones{}, counters{},
/// derived{}}`. Zones and counters that never fired are omitted.
///
/// Errors: `error.OutOfMemory`.
pub fn reportJsonOf(a: *const Accumulators, gpa: std.mem.Allocator, out: *std.ArrayList(u8)) !void {
    const f = framesOf(a);
    try out.print(
        gpa,
        "{{\"frames\":{d},\"total_ms\":{d:.4},\"wall_ms\":{d:.4},\"timer_ghz\":{d:.4},\"fine_counters\":{},\"zones\":{{",
        .{
            f,
            zoneMsOf(a, .frame),
            @as(f64, @floatFromInt(a.run_ns)) / 1e6,
            if (nsPerTickOf(a) > 0) 1.0 / nsPerTickOf(a) else 0,
            fine,
        },
    );

    var first = true;
    for (std.enums.values(Zone)) |z| {
        if (a.zone_calls[@intFromEnum(z)] == 0) continue;
        if (!first) try out.append(gpa, ',');
        first = false;
        try out.print(gpa, "\"{s}\":{{\"ms_per_frame\":{d:.5},\"total_ms\":{d:.4},\"calls\":{d}}}", .{
            @tagName(z),
            zoneMs(z) / @as(f64, @floatFromInt(f)),
            zoneMs(z),
            a.zone_calls[@intFromEnum(z)],
        });
    }

    try out.appendSlice(gpa, "},\"counters\":{");
    first = true;
    for (std.enums.values(Counter)) |c| {
        const n = get(c);
        if (n == 0) continue;
        if (!first) try out.append(gpa, ',');
        first = false;
        try out.print(gpa, "\"{s}\":{d}", .{ @tagName(c), n });
    }

    try out.appendSlice(gpa, "},\"derived\":{");
    var d: std.ArrayList(Derived) = .empty;
    defer d.deinit(gpa);
    try derivedOf(a, &d, gpa);
    for (d.items, 0..) |item, i| {
        if (i != 0) try out.append(gpa, ',');
        try out.print(gpa, "\"{s}\":{{\"value\":{d:.5},\"unit\":\"{s}\",\"hint\":\"{s}\"}}", .{
            item.name, item.value, item.unit, item.hint,
        });
    }
    try out.appendSlice(gpa, "}}\n");
}

/// `reportJsonOf` for the live window.
pub fn reportJson(gpa: std.mem.Allocator, out: *std.ArrayList(u8)) !void {
    return reportJsonOf(&acc, gpa, out);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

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

test "report and json are produced and self consistent" {
    const gpa = testing.allocator;
    beginRun(0);
    count(.frames, 4);
    count(.pixels, 100);
    count(.rays_primary, 100);
    count(.dda_steps, 3000);
    count(.contacts, 40);
    count(.contacts_warm_started, 30);
    count(.bodies, 2);
    count(.bodies_dynamic, 2);
    count(.bodies_awake, 1);
    {
        const z = begin(.frame);
        z.end();
    }
    endRun(4_000_000);

    var text: std.ArrayList(u8) = .empty;
    defer text.deinit(gpa);
    try report(gpa, &text);
    try testing.expect(std.mem.indexOf(u8, text.items, "dda_steps_per_ray") != null);
    try testing.expect(std.mem.indexOf(u8, text.items, "warm_start_hit_rate") != null);

    var json: std.ArrayList(u8) = .empty;
    defer json.deinit(gpa);
    try reportJson(gpa, &json);
    const parsed = try std.json.parseFromSlice(std.json.Value, gpa, json.items, .{});
    defer parsed.deinit();
    try testing.expectEqual(@as(i64, 4), parsed.value.object.get("frames").?.integer);
    try testing.expectEqual(
        @as(i64, 3000),
        parsed.value.object.get("counters").?.object.get("dda_steps").?.integer,
    );
    const dda = parsed.value.object.get("derived").?.object.get("dda_steps_per_ray").?;
    try testing.expectApproxEqAbs(@as(f64, 30.0), dda.object.get("value").?.float, 1e-6);
}

test "derived metrics survive an empty run" {
    const gpa = testing.allocator;
    acc.reset();
    var d: std.ArrayList(Derived) = .empty;
    defer d.deinit(gpa);
    try derived(&d, gpa);
    for (d.items) |item| try testing.expect(!std.math.isNan(item.value));
}
