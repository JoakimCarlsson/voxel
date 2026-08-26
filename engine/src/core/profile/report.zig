//! Formatting a measurement window as text, as JSON, and as derived ratios.
//!
//! Everything here is a pure function of an `Accumulators`, so a snapshot can be
//! rendered as readily as the live window. `profile` re-exports all of it, and
//! callers should reach it through there.
//!
//! # Derived ratios
//!
//! `derivedOf` computes quantities that localise a cost rather than just sizing
//! it: cost per ray, steps per ray, lookups per step. Each carries a `hint`
//! describing what a bad value means, so output is interpretable without the
//! source at hand. Adding a counter that makes a ratio meaningful should come
//! with the ratio. Metrics whose inputs were never counted are omitted rather
//! than reported as zero, so an absent row means "not measured" and a zero means
//! "measured zero".
//!
//! # Stability
//!
//! Metric and zone names are the report's contract: reports get diffed across
//! runs, so renaming one breaks comparison with old data. The `% frame` column
//! is only meaningful while `Zone.frame` encloses every other zone.
//!
//! Allocation: every entry point appends to a caller-owned list and can return
//! `error.OutOfMemory`.
//!
//! Thread safety: none. Read a window only after the workers have flushed.
const std = @import("std");

const profile = @import("../profile.zig");
const Accumulators = profile.Accumulators;
const Counter = profile.Counter;
const Zone = profile.Zone;
const acc = &profile.acc;
const fine = profile.fine;
const framesOf = profile.framesOf;
const getOf = profile.getOf;
const nsPerTickOf = profile.nsPerTickOf;
const ratio = profile.ratio;
const zoneMsOf = profile.zoneMsOf;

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
            .hint = "node and body boxes tested per device ray; logarithmic in body count while the BVH is uploaded, and equal to body count if the shader fell back to its linear loop",
        });
    }

    if (getOf(a, .queries) > 0) {
        try out.append(gpa, .{
            .name = "query_aabb_tests_per_ray",
            .value = ratio(getOf(a, .query_aabb_tests), getOf(a, .query_rays)),
            .unit = "tests",
            .hint = "the CPU query broadphase; node and body boxes tested per ray, so logarithmic in body count",
        });
        try out.append(gpa, .{
            .name = "query_dda_steps_per_ray",
            .value = ratio(getOf(a, .query_dda_steps), getOf(a, .query_rays)),
            .unit = "steps",
            .hint = "voxel steps per CPU ray; 0 means every query ran at .body precision, or the fine counters are compiled out",
        });
        try out.append(gpa, .{
            .name = "us_per_query",
            .value = if (getOf(a, .queries) > 0)
                zoneMsOf(a, .query) * 1000.0 / @as(f64, @floatFromInt(getOf(a, .queries)))
            else
                0,
            .unit = "us",
            .hint = "cost of one CPU query; rising linearly with body count means the broadphase stopped pruning",
        });
        try out.append(gpa, .{
            .name = "query_results_dropped_per_query",
            .value = ratio(getOf(a, .query_results_dropped), getOf(a, .queries)),
            .unit = "results",
            .hint = "multi-hit results that did not fit the caller's slice; non-zero means the caller is being told less than the world knows",
        });
    }

    if (getOf(a, .bvh_builds) > 0) {
        try out.append(gpa, .{
            .name = "bvh_build_ms",
            .value = zoneMsOf(a, .bvh) / @as(f64, @floatFromInt(f)),
            .unit = "ms",
            .hint = "tree build per frame, summed over every consumer; compare against narrowphase and query to see whether the index pays for itself",
        });
        try out.append(gpa, .{
            .name = "bvh_nodes_per_build",
            .value = ratio(getOf(a, .bvh_nodes), getOf(a, .bvh_builds)),
            .unit = "nodes",
            .hint = "approaches 2x body count; far below it means most bodies share a leaf",
        });
        try out.append(gpa, .{
            .name = "bvh_depth_per_build",
            .value = ratio(getOf(a, .bvh_depth), getOf(a, .bvh_builds)),
            .unit = "levels",
            .hint = "log2 of body count on a well spread scene; near Bvh.max_depth means the split heuristic is degenerating",
        });
        try out.append(gpa, .{
            .name = "bvh_overflow_rate",
            .value = ratio(getOf(a, .bvh_overflows), getOf(a, .bvh_builds)),
            .unit = "fraction",
            .hint = "builds that hit config.budget.bvh_nodes or Bvh.max_depth and emitted an oversized leaf; correct but slow, so non-zero means raise the budget",
        });
    }

    if (getOf(a, .broadphase_aabb_tests) > 0) {
        try out.append(gpa, .{
            .name = "broadphase_aabb_tests_per_body",
            .value = ratio(getOf(a, .broadphase_aabb_tests), getOf(a, .bodies_awake)),
            .unit = "tests",
            .hint = "boxes tested per awake body to find its neighbours; equals body count without a spatial index",
        });
        try out.append(gpa, .{
            .name = "broadphase_candidates_per_body",
            .value = ratio(getOf(a, .broadphase_candidates), getOf(a, .bodies_awake)),
            .unit = "pairs",
            .hint = "pairs the narrowphase was handed per awake body; this times the surface voxel count is the narrowphase's work",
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
            .name = "contact_reduction_ratio",
            .value = ratio(getOf(a, .contacts), getOf(a, .contacts_raw)),
            .unit = "fraction",
            .hint = "share of generated contacts that reach the solver; 1 means reduction found no shared planes",
        });
        try out.append(gpa, .{
            .name = "points_per_manifold",
            .value = ratio(getOf(a, .contacts), getOf(a, .manifolds)),
            .unit = "points",
            .hint = "at most contacts.max_manifold_points; well below it means most planes carry too few contacts to reduce",
        });
        try out.append(gpa, .{
            .name = "unreduced_fraction",
            .value = ratio(getOf(a, .contacts_unreduced), getOf(a, .contacts)),
            .unit = "fraction",
            .hint = "share of the solve on planes too small to reduce; near 1 means the geometry is fractured rather than flat",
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

    if (getOf(a, .stress_bodies) > 0) {
        try out.append(gpa, .{
            .name = "stress_voxels_per_body",
            .value = ratio(getOf(a, .stress_voxels_examined), getOf(a, .stress_bodies)),
            .unit = "voxels",
            .hint = "voxels the load solve walked per body it solved; this is what the stress zone costs, and it is the whole body rather than the part that was hit",
        });
        try out.append(gpa, .{
            .name = "stress_failures_per_body",
            .value = ratio(getOf(a, .stress_failures), getOf(a, .stress_bodies)),
            .unit = "voxels",
            .hint = "everything over its limit in one step, so it is the size of the section that gave way; single digits mean a tear is crawling a voxel at a time instead of taking a section, and 0 across a whole window means nothing in the scene is loaded past its strength",
        });
    }

    if (getOf(a, .impact_bodies) > 0) {
        try out.append(gpa, .{
            .name = "impact_voxels_per_body",
            .value = ratio(getOf(a, .impact_voxels_examined), getOf(a, .impact_bodies)),
            .unit = "voxels",
            .hint = "voxels the impact solve walked per collision it answered; this is what the impact zone costs, and it is the whole body rather than the part that was hit",
        });
        try out.append(gpa, .{
            .name = "impact_failures_per_body",
            .value = ratio(getOf(a, .impact_failures), getOf(a, .impact_bodies)),
            .unit = "voxels",
            .hint = "voxels a hard landing costs the body that made it; 0 across a window means every impact was inside what the material carries, and a figure near impact_voxels_per_body means bodies are being erased rather than broken up",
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
    return derivedOf(acc, out, gpa);
}

/// Append a human-readable report of `a` to `out`: zones, counters, then ratios.
///
/// Every figure comes from `a`, so a snapshot renders as its own numbers rather
/// than the live window's. Includes the measured timer rate and the window's
/// wall-clock duration, so a wrong tick rate is visible instead of silently
/// scaling every figure.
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
    try out.print(gpa, "  {s:<14} {s:>9} {s:>9} {s:>9} {s:>7} {s:>10}\n", .{
        "zone", "ms/frame", "ms/call", "total ms", "% frame", "calls/frame",
    });

    for (std.enums.values(Zone)) |z| {
        const calls = a.zone_calls[@intFromEnum(z)];
        if (calls == 0) continue;
        const ms = zoneMsOf(a, z);
        try out.print(gpa, "  {s:<14} {d:>9.3} {d:>9.3} {d:>9.2} {d:>6.1}% {d:>10.1}\n", .{
            @tagName(z),
            ms / @as(f64, @floatFromInt(f)),
            ms / @as(f64, @floatFromInt(calls)),
            ms,
            if (total > 0) 100.0 * ms / total else 0,
            ratio(calls, f),
        });
    }

    try out.appendSlice(gpa, "\ncounters (per frame)\n");
    for (std.enums.values(Counter)) |c| {
        if (c == .frames) continue;
        const n = getOf(a, c);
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
    return reportOf(acc, gpa, out);
}

/// Append the same report of `a` to `out` as a single JSON object, terminated by
/// a newline.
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
            zoneMsOf(a, z) / @as(f64, @floatFromInt(f)),
            zoneMsOf(a, z),
            a.zone_calls[@intFromEnum(z)],
        });
    }

    try out.appendSlice(gpa, "},\"counters\":{");
    first = true;
    for (std.enums.values(Counter)) |c| {
        const n = getOf(a, c);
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
    return reportJsonOf(acc, gpa, out);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

const begin = profile.begin;
const beginRun = profile.beginRun;
const count = profile.count;
const endRun = profile.endRun;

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

test "a snapshot reports its own numbers, not the live window's" {
    const gpa = testing.allocator;
    beginRun(0);
    count(.frames, 2);
    count(.contacts, 100);
    endRun(1_000_000);

    const taken = profile.acc;

    acc.reset();
    beginRun(0);
    count(.frames, 7);
    count(.contacts, 999);
    endRun(1_000_000);

    var json: std.ArrayList(u8) = .empty;
    defer json.deinit(gpa);
    try reportJsonOf(&taken, gpa, &json);

    const parsed = try std.json.parseFromSlice(std.json.Value, gpa, json.items, .{});
    defer parsed.deinit();
    try testing.expectEqual(@as(i64, 2), parsed.value.object.get("frames").?.integer);
    try testing.expectEqual(
        @as(i64, 100),
        parsed.value.object.get("counters").?.object.get("contacts").?.integer,
    );
}
