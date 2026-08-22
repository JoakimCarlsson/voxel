//! CPU voxel raymarcher.
//!
//! Renders a `World` into a `Framebuffer` by marching one primary ray per pixel
//! through every body's voxel grid, with an optional shadow ray per hit. No
//! meshing and no vertex data are involved.
//!
//! # Traversal
//!
//! Per body: transform the ray into the body's voxel lattice, clip it to the
//! body's bounds, then step cell to cell with a 3D DDA. Empty space is skipped
//! at two granularities -- an absent chunk, then an empty `Chunk.mip_block` --
//! by jumping to the far side of the empty region instead of stepping through it.
//! The nearest hit across all bodies wins.
//!
//! Cost is therefore driven by three things, all of which the profiler reports
//! per ray: bodies tested (`aabb_tests_per_ray`), cells stepped
//! (`dda_steps_per_ray`), and rays cast (`rays_per_pixel`).
//!
//! # Conventions
//!
//! Distances passed in and returned are metres in world space. Bodies must have
//! current bounds; a dirty body forces a full grid scan per ray, which is orders
//! of magnitude slower.
//!
//! # Threading
//!
//! `renderThreaded` splits the framebuffer into horizontal bands and renders
//! them concurrently. Bands partition the output, so no locking is needed; the
//! world must not be mutated during a render.
//!
//! Pixels are `0x00RRGGBB`.
const std = @import("std");
const config = @import("../config.zig");
const material = @import("../voxel/material.zig");
const math = @import("../math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");
const Chunk = @import("../voxel/Chunk.zig");
const World = @import("../World.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// A CPU render target.
pub const Framebuffer = struct {
    width: u32,
    height: u32,
    /// `width * height` pixels, row-major from the top, as `0x00RRGGBB`.
    pixels: []u32,

    pub fn init(gpa: std.mem.Allocator, width: u32, height: u32) !Framebuffer {
        return .{
            .width = width,
            .height = height,
            .pixels = try gpa.alloc(u32, width * height),
        };
    }

    pub fn deinit(self: *Framebuffer, gpa: std.mem.Allocator) void {
        gpa.free(self.pixels);
        self.* = undefined;
    }

    pub fn at(self: Framebuffer, x: u32, y: u32) *u32 {
        return &self.pixels[y * self.width + x];
    }
};

/// A pinhole camera.
pub const Camera = struct {
    /// Eye position in world metres.
    pos: Vec3 = Vec3.init(3, 1.6, 9),
    /// Rotation about +Y in radians. Zero looks along -Z.
    yaw: f32 = 0,
    /// Rotation above the horizon in radians, clamped by `look`.
    pitch: f32 = -0.1,
    /// Vertical field of view in radians.
    fov: f32 = 1.1,

    pub const Basis = struct { forward: Vec3, right: Vec3, up: Vec3 };

    /// Orthonormal camera basis derived from `yaw` and `pitch`.
    pub fn basis(c: Camera) Basis {
        const cp = @cos(c.pitch);
        const forward = Vec3.init(
            @sin(c.yaw) * cp,
            @sin(c.pitch),
            -@cos(c.yaw) * cp,
        ).normalize();
        const right = forward.cross(Vec3.init(0, 1, 0)).normalize();
        return .{ .forward = forward, .right = right, .up = right.cross(forward) };
    }

    /// Translate the camera, in metres.
    ///
    /// Forward and right are taken in the horizontal plane, so looking up or
    /// down does not change where forward motion goes. Up is world up.
    pub fn move(c: *Camera, forward_amount: f32, right_amount: f32, up_amount: f32) void {
        const b = c.basis();
        const flat = Vec3.init(b.forward.x, 0, b.forward.z).normalize();
        c.pos = c.pos
            .add(flat.scale(forward_amount))
            .add(b.right.scale(right_amount))
            .add(Vec3.init(0, up_amount, 0));
    }

    /// Rotate the camera by the given deltas in radians.
    ///
    /// Pitch is clamped just short of vertical, so the basis cannot degenerate.
    pub fn look(c: *Camera, dyaw: f32, dpitch: f32) void {
        c.yaw += dyaw;
        const limit = std.math.pi * 0.49;
        c.pitch = std.math.clamp(c.pitch + dpitch, -limit, limit);
    }
};

/// Render features, switchable at runtime.
///
/// Each one is separately measurable: disabling it and comparing frame times
/// gives its cost directly.
pub const Settings = struct {
    /// Cast one shadow ray towards the sun per lit hit. Roughly doubles ray
    /// count on surfaces facing the light.
    shadows: bool = true,
    /// Draw the infinite checkered plane at y = 0. Analytic, so it costs almost
    /// nothing.
    ground_plane: bool = true,
    /// Distance a shadow ray travels before it is treated as unoccluded, in
    /// metres.
    shadow_distance: f32 = 40.0,
    /// Far clip for primary rays, in metres.
    max_distance: f32 = 200.0,

    pub const default: Settings = .{};
};

/// A ray intersection with a voxel.
pub const Hit = struct {
    /// Distance from the ray origin, in metres.
    t: f32,
    /// Unit outward surface normal, in world space.
    normal: Vec3,
    /// Material index of the voxel that was hit.
    mat: u8,
    /// Body the voxel belongs to.
    body: Body.Id,
};

/// Intersect a ray with an axis-aligned box.
///
///   o:     ray origin
///   inv_d: componentwise reciprocal of the direction; infinities are fine
///   lo, hi: box corners
///
/// Returns entry distance, exit distance, and the axis of the entry plane, or
/// null when the ray misses. `t0` is negative when the origin is inside.
///
/// The entry axis is not incidental: a ray that hits geometry in the first cell
/// it enters has no previous step to take a surface normal from, and the entry
/// face is the only thing that knows which way that surface points.
fn slab(o: Vec3, inv_d: Vec3, lo: Vec3, hi: Vec3) ?struct { t0: f32, t1: f32, axis: u8 } {
    const tx0 = (lo.x - o.x) * inv_d.x;
    const tx1 = (hi.x - o.x) * inv_d.x;
    const ty0 = (lo.y - o.y) * inv_d.y;
    const ty1 = (hi.y - o.y) * inv_d.y;
    const tz0 = (lo.z - o.z) * inv_d.z;
    const tz1 = (hi.z - o.z) * inv_d.z;

    const near_x = @min(tx0, tx1);
    const near_y = @min(ty0, ty1);
    const near_z = @min(tz0, tz1);

    var t0 = near_x;
    var axis: u8 = 0;
    if (near_y > t0) {
        t0 = near_y;
        axis = 1;
    }
    if (near_z > t0) {
        t0 = near_z;
        axis = 2;
    }

    const t1 = @min(@min(@max(tx0, tx1), @max(ty0, ty1)), @max(tz0, tz1));
    if (t1 < @max(t0, 0)) return null;
    return .{ .t0 = t0, .t1 = t1, .axis = axis };
}

/// Upper bound on DDA steps per body, so a degenerate ray terminates.
///
/// Hitting it returns a miss, which shows up as a visible hole rather than a
/// hang.
const max_steps = 4096;

/// March a ray through one body.
///
///   ro:    ray origin in world metres
///   rd:    unit ray direction in world space
///   max_t: farthest distance of interest, in metres
///
/// Returns the nearest hit within `max_t`, or null.
///
/// Requires `body.voxelBounds` to be cheap, meaning the body is not dirty;
/// otherwise every call rescans the whole grid.
pub fn traceBody(body: *const Body, id: Body.Id, ro: Vec3, rd: Vec3, max_t: f32) ?Hit {
    profile.countFine(.aabb_tests, 1);
    // Cached. The uncached path scans every chunk's bitset, which at one call
    // per ray costs orders of magnitude more than the traversal itself.
    const bounds = body.voxelBounds() orelse return null;

    // Into the body's own voxel lattice, where every cell is exactly 1 unit.
    const o = body.worldToLocal(ro).scale(1.0 / config.voxel_size);
    const d = body.rot.rotateInv(rd); // rotation preserves length
    const inv_d = Vec3.init(
        if (d.x != 0) 1.0 / d.x else std.math.inf(f32),
        if (d.y != 0) 1.0 / d.y else std.math.inf(f32),
        if (d.z != 0) 1.0 / d.z else std.math.inf(f32),
    );

    const lo = bounds.min.toVec3();
    const hi = Vec3.init(
        @floatFromInt(bounds.max.x + 1),
        @floatFromInt(bounds.max.y + 1),
        @floatFromInt(bounds.max.z + 1),
    );
    const span = slab(o, inv_d, lo, hi) orelse return null;

    const t_enter = @max(span.t0, 0);
    const limit = @min(span.t1, max_t / config.voxel_size);
    if (t_enter > limit) return null;

    // Amanatides & Woo setup.
    const p = o.add(d.scale(t_enter));
    var cell = p.floorToI();

    const step = IVec3.init(
        if (d.x > 0) 1 else if (d.x < 0) -1 else 0,
        if (d.y > 0) 1 else if (d.y < 0) -1 else 0,
        if (d.z > 0) 1 else if (d.z < 0) -1 else 0,
    );
    const t_delta = Vec3.init(@abs(inv_d.x), @abs(inv_d.y), @abs(inv_d.z));

    // Distance from the entry point to the next lattice plane on each axis.
    var t_max = Vec3.init(
        nextBoundary(p.x, cell.x, step.x, t_delta.x, t_enter),
        nextBoundary(p.y, cell.y, step.y, t_delta.y, t_enter),
        nextBoundary(p.z, cell.z, step.z, t_delta.z, t_enter),
    );

    // The axis of the face the ray came in through. If the ray started inside
    // the box there is no entry face, so fall back to the dominant direction
    // component; that case only happens with the camera buried in geometry,
    // where the normal is cosmetic.
    var axis: u8 = if (span.t0 >= 0) span.axis else dominantAxis(d);
    var t = t_enter;

    // The chunk the traversal is currently inside, so a step costs a bit test
    // rather than a hash lookup. Absent chunks are skipped whole: 32 voxels of
    // empty air are one jump, not 32 steps.
    var cached_coord: IVec3 = .{ .x = std.math.minInt(i32), .y = 0, .z = 0 };
    var cached_chunk: ?Chunk.Ptr = null;

    var steps: u32 = 0;
    while (steps < max_steps) : (steps += 1) {
        if (t > limit) return null;
        profile.countFine(.dda_steps, 1);

        const coord = Chunk.chunkCoord(cell);
        if (!coord.eql(cached_coord)) {
            cached_coord = coord;
            cached_chunk = body.grid.chunkAt(coord);
            // Counted separately from the step: at 1.0 lookups per step the
            // hash lookup is the cost; well below 1.0 means the chunk cache is
            // doing its job.
            profile.countFine(.chunk_lookups, 1);
        }

        const chunk = cached_chunk orelse {
            // Empty chunk: jump to the far side of it.
            const exit = chunkExit(o, d, inv_d, coord);
            if (!skipTo(exit, o, d, &t, &cell, &t_max, &axis, step, t_delta, limit)) {
                if (!std.math.isFinite(exit.t) or !(exit.t > t)) {
                    if (!advance(&cell, &t, &t_max, &axis, step, t_delta)) return null;
                    continue;
                }
                return null;
            }
            continue;
        };

        const local = Chunk.localCoord(cell);

        // Second level: an empty 8-cubed block inside an existing chunk.
        if (!chunk.mipOccupied(local)) {
            const block_origin = Chunk.chunkOrigin(coord).add(.{
                .x = @divTrunc(local.x, Chunk.mip_block) * Chunk.mip_block,
                .y = @divTrunc(local.y, Chunk.mip_block) * Chunk.mip_block,
                .z = @divTrunc(local.z, Chunk.mip_block) * Chunk.mip_block,
            });
            const exit = boxExit(o, d, inv_d, block_origin.toVec3(), Chunk.mip_block);
            if (!skipTo(exit, o, d, &t, &cell, &t_max, &axis, step, t_delta, limit)) {
                if (!std.math.isFinite(exit.t) or !(exit.t > t)) {
                    if (!advance(&cell, &t, &t_max, &axis, step, t_delta)) return null;
                    continue;
                }
                return null;
            }
            continue;
        }

        if (chunk.isSolid(local)) {
            var local_n = Vec3.zero;
            const sign: f32 = switch (axis) {
                0 => if (step.x > 0) -1 else 1,
                1 => if (step.y > 0) -1 else 1,
                else => if (step.z > 0) -1 else 1,
            };
            switch (axis) {
                0 => local_n.x = sign,
                1 => local_n.y = sign,
                else => local_n.z = sign,
            }
            return .{
                .t = t * config.voxel_size,
                .normal = body.rot.rotate(local_n),
                .mat = chunk.get(local),
                .body = id,
            };
        }

        if (!advance(&cell, &t, &t_max, &axis, step, t_delta)) return null;
    }
    return null;
}

/// Move the traversal to just past `exit` and re-seed the DDA there.
///
/// Returns false when the jump is unusable -- no forward progress, or past the
/// ray's limit -- leaving the caller to choose between a single step and giving
/// up. Advancing slightly past the boundary is what guarantees the next
/// iteration lands in a different cell and the loop terminates.
fn skipTo(
    exit: Exit,
    o: Vec3,
    d: Vec3,
    t: *f32,
    cell: *IVec3,
    t_max: *Vec3,
    axis: *u8,
    step: IVec3,
    t_delta: Vec3,
    limit: f32,
) bool {
    if (!std.math.isFinite(exit.t) or !(exit.t > t.*)) return false;
    // Land clear of the boundary plane; scaled with magnitude so it still lands
    // inside the next cell at large distances.
    const nudge = @max(1e-4, @abs(exit.t) * 1e-6);
    const next = exit.t + nudge;
    if (next > limit) return false;

    t.* = next;
    const q = o.add(d.scale(next));
    cell.* = q.floorToI();
    t_max.* = .{
        .x = nextBoundary(q.x, cell.x, step.x, t_delta.x, next),
        .y = nextBoundary(q.y, cell.y, step.y, t_delta.y, next),
        .z = nextBoundary(q.z, cell.z, step.z, t_delta.z, next),
    };
    axis.* = exit.axis;
    return true;
}

/// Take one DDA step to the nearest lattice plane, updating cell, distance,
/// per-axis crossing distances and the last-crossed axis.
///
/// Returns false when the ray cannot advance, which happens only for a zero
/// direction component on the chosen axis.
fn advance(
    cell: *IVec3,
    t: *f32,
    t_max: *Vec3,
    axis: *u8,
    step: IVec3,
    t_delta: Vec3,
) bool {
    if (t_max.x < t_max.y and t_max.x < t_max.z) {
        if (step.x == 0) return false;
        cell.x += step.x;
        t.* = t_max.x;
        t_max.x += t_delta.x;
        axis.* = 0;
    } else if (t_max.y < t_max.z) {
        if (step.y == 0) return false;
        cell.y += step.y;
        t.* = t_max.y;
        t_max.y += t_delta.y;
        axis.* = 1;
    } else {
        if (step.z == 0) return false;
        cell.z += step.z;
        t.* = t_max.z;
        t_max.z += t_delta.z;
        axis.* = 2;
    }
    return true;
}

/// Distance along the ray to where it leaves an axis-aligned box of `size`
/// voxels at `origin`, and which axis it leaves through.
///
/// Used at two levels: whole chunks that do not exist, and empty mip blocks
/// inside chunks that do. The second one is what matters for a hollow building,
/// whose interior air sits inside occupied chunks.
/// Where a ray leaves a box, and through which axis.
const Exit = struct { t: f32, axis: u8 };

fn boxExit(o: Vec3, d: Vec3, inv_d: Vec3, origin: Vec3, dim: f32) Exit {
    var best: f32 = std.math.inf(f32);
    var axis: u8 = 0;
    if (d.x != 0) {
        const plane = if (d.x > 0) origin.x + dim else origin.x;
        const t = (plane - o.x) * inv_d.x;
        if (t < best) {
            best = t;
            axis = 0;
        }
    }
    if (d.y != 0) {
        const plane = if (d.y > 0) origin.y + dim else origin.y;
        const t = (plane - o.y) * inv_d.y;
        if (t < best) {
            best = t;
            axis = 1;
        }
    }
    if (d.z != 0) {
        const plane = if (d.z > 0) origin.z + dim else origin.z;
        const t = (plane - o.z) * inv_d.z;
        if (t < best) {
            best = t;
            axis = 2;
        }
    }
    return .{ .t = best, .axis = axis };
}

fn chunkExit(o: Vec3, d: Vec3, inv_d: Vec3, coord: IVec3) Exit {
    return boxExit(o, d, inv_d, Chunk.chunkOrigin(coord).toVec3(), @floatFromInt(Chunk.dim));
}

fn nextBoundary(p: f32, cell: i32, step: i32, delta: f32, t_enter: f32) f32 {
    if (step == 0) return std.math.inf(f32);
    const c: f32 = @floatFromInt(cell);
    const frac = if (step > 0) (c + 1.0 - p) else (p - c);
    return t_enter + frac * delta;
}

fn dominantAxis(d: Vec3) u8 {
    const ax = @abs(d.x);
    const ay = @abs(d.y);
    const az = @abs(d.z);
    if (ax >= ay and ax >= az) return 0;
    if (ay >= az) return 1;
    return 2;
}

/// Nearest hit across every body in the world, or null.
///
/// Tests all bodies; there is no spatial index over them, so cost is linear in
/// body count. The ground plane is not included.
pub fn trace(world: *World, ro: Vec3, rd: Vec3, max_t: f32) ?Hit {
    var best: ?Hit = null;
    var limit = max_t;
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        if (traceBody(e.ptr, e.id, ro, rd, limit)) |hit| {
            if (best == null or hit.t < best.?.t) {
                best = hit;
                limit = hit.t;
            }
        }
    }
    return best;
}

// -- shading -----------------------------------------------------------------

const sun = Vec3{ .x = 0.45, .y = 0.8, .z = 0.35 };

fn pack(r: f32, g: f32, b: f32) u32 {
    const ri: u32 = @intFromFloat(std.math.clamp(r, 0, 1) * 255.0);
    const gi: u32 = @intFromFloat(std.math.clamp(g, 0, 1) * 255.0);
    const bi: u32 = @intFromFloat(std.math.clamp(b, 0, 1) * 255.0);
    return (ri << 16) | (gi << 8) | bi;
}

fn materialColor(mat: u8) Vec3 {
    return switch (mat) {
        material.concrete => Vec3.init(0.72, 0.71, 0.68),
        material.wood => Vec3.init(0.55, 0.36, 0.20),
        else => Vec3.init(0.8, 0.2, 0.8), // unmistakable, so a bad index shows
    };
}

fn sky(rd: Vec3) Vec3 {
    const t = std.math.clamp(rd.y * 0.5 + 0.5, 0, 1);
    return Vec3.init(0.28, 0.42, 0.62).scale(t).add(Vec3.init(0.82, 0.85, 0.88).scale(1 - t));
}

/// Intersect the infinite plane at y = 0, analytically.
///
/// Returns the distance and shaded colour, or null when the ray points away
/// from it. Colour fades to sky with distance so the horizon has no hard edge.
fn ground(ro: Vec3, rd: Vec3) ?struct { t: f32, color: Vec3 } {
    if (rd.y >= -1e-6) return null;
    const t = -ro.y / rd.y;
    if (t <= 0) return null;
    const p = ro.add(rd.scale(t));
    const cx = @floor(p.x * 0.5);
    const cz = @floor(p.z * 0.5);
    const checker = @mod(cx + cz, 2.0) < 0.5;
    const base: Vec3 = if (checker) Vec3.init(0.34, 0.35, 0.33) else Vec3.init(0.28, 0.29, 0.27);
    // Fade to sky with distance so the plane does not read as a hard edge.
    const fade = std.math.clamp(t / 60.0, 0, 1);
    return .{ .t = t, .color = base.scale(1 - fade).add(sky(rd).scale(fade)) };
}

fn shade(world: *World, ro: Vec3, rd: Vec3, settings: Settings) Vec3 {
    profile.countFine(.rays_primary, 1);
    const hit = trace(world, ro, rd, settings.max_distance);
    const g = if (settings.ground_plane) ground(ro, rd) else null;

    if (hit == null and g == null) return sky(rd);
    if (hit == null) return g.?.color;
    if (g != null and g.?.t < hit.?.t) return g.?.color;

    const h = hit.?;
    const base = materialColor(h.mat);
    const lambert = @max(h.normal.dot(sun.normalize()), 0.0);

    // One shadow ray towards the sun. Cheap, and it is what makes the
    // destruction legible: holes read as holes.
    var lit: f32 = 1.0;
    if (settings.shadows and lambert > 0) {
        // The offset has to clear the voxel the ray just hit, not a fraction of
        // it: start the shadow ray inside that same cell and it immediately
        // hits its own surface, which shows up as black speckle everywhere.
        const p = ro.add(rd.scale(h.t)).add(h.normal.scale(config.voxel_size * 1.01));
        profile.countFine(.rays_shadow, 1);
        if (trace(world, p, sun.normalize(), settings.shadow_distance) != null) lit = 0.0;
    }

    const ambient = 0.32 + 0.18 * h.normal.y;
    const l = ambient + 0.85 * lambert * lit;
    return base.scale(l);
}

/// Render the world into `fb`.
/// Render the framebuffer rows in `[y0, y1)`.
///
/// Reads the world and writes only its own rows, so bands may run concurrently.
/// Does not open a profiler zone or count pixels; callers do that once for the
/// whole frame.
pub fn renderBand(
    world: *World,
    cam: Camera,
    fb: Framebuffer,
    settings: Settings,
    y0: u32,
    y1: u32,
) void {
    const b = cam.basis();
    const aspect = @as(f32, @floatFromInt(fb.width)) / @as(f32, @floatFromInt(fb.height));
    const scale = @tan(cam.fov * 0.5);

    var y: u32 = y0;
    while (y < y1) : (y += 1) {
        const py = (1.0 - 2.0 * (@as(f32, @floatFromInt(y)) + 0.5) /
            @as(f32, @floatFromInt(fb.height))) * scale;
        var x: u32 = 0;
        while (x < fb.width) : (x += 1) {
            const px = (2.0 * (@as(f32, @floatFromInt(x)) + 0.5) /
                @as(f32, @floatFromInt(fb.width)) - 1.0) * scale * aspect;
            const rd = b.forward
                .add(b.right.scale(px))
                .add(b.up.scale(py))
                .normalize();
            const c = shade(world, cam.pos, rd, settings);
            fb.at(x, y).* = pack(c.x, c.y, c.z);
        }
    }
}

/// Render the whole framebuffer on the calling thread.
pub fn render(world: *World, cam: Camera, fb: Framebuffer, settings: Settings) void {
    const zone = profile.begin(.render);
    defer zone.end();
    profile.count(.pixels, @as(u64, fb.width) * fb.height);
    renderBand(world, cam, fb, settings, 0, fb.height);
}

/// Worker body for one band.
///
/// Flushes this thread's profiler counters before returning, so the totals are
/// complete once the group has been awaited.
fn bandTask(
    world: *World,
    cam: Camera,
    fb: Framebuffer,
    settings: Settings,
    y0: u32,
    y1: u32,
) void {
    renderBand(world, cam, fb, settings, y0, y1);
    profile.flushThread();
}

/// Render the framebuffer across `bands` concurrent tasks.
///
///   io:    provides the worker pool
///   bands: number of horizontal bands; 1, or more than the row count, renders
///          on the calling thread instead
///
/// The calling thread renders the first band rather than idling. The world must
/// not be mutated for the duration.
pub fn renderThreaded(
    world: *World,
    cam: Camera,
    fb: Framebuffer,
    settings: Settings,
    io: std.Io,
    bands: u32,
) void {
    const zone = profile.begin(.render);
    defer zone.end();
    profile.count(.pixels, @as(u64, fb.width) * fb.height);

    const n = @max(bands, 1);
    if (n == 1 or fb.height < n) {
        renderBand(world, cam, fb, settings, 0, fb.height);
        return;
    }

    var group: std.Io.Group = .init;
    const rows_per_band = fb.height / n;

    // The last band takes the remainder, and the calling thread renders one of
    // the bands itself rather than idling while the workers run.
    var i: u32 = 1;
    while (i < n) : (i += 1) {
        const y0 = i * rows_per_band;
        const y1 = if (i + 1 == n) fb.height else (i + 1) * rows_per_band;
        group.async(io, bandTask, .{ world, cam, fb, settings, y0, y1 });
    }
    renderBand(world, cam, fb, settings, 0, rows_per_band);
    group.await(io) catch {};
}

/// Trace a ray straight out of the camera and return what it hits.
///
/// Returns the world-space impact point and the hit, or null if nothing is
/// within `max_t`. The ground plane is not included.
pub fn pick(world: *World, cam: Camera, max_t: f32) ?struct { point: Vec3, hit: Hit } {
    const b = cam.basis();
    const h = trace(world, cam.pos, b.forward, max_t) orelse return null;
    return .{ .point = cam.pos.add(b.forward.scale(h.t)), .hit = h };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const edit = @import("../voxel/edit.zig");

test "a ray straight down hits the top of a slab" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(9, 4, 9), material.concrete);
    try body.refresh(w.gpa);

    // Straight down through the middle of the slab.
    const top = 5.0 * config.voxel_size; // slab occupies y in [0, 0.5)
    const ro = Vec3.init(0.5, 5.0, 0.5);
    const hit = trace(&w, ro, Vec3.init(0, -1, 0), 100).?;

    try testing.expectApproxEqAbs(5.0 - top, hit.t, 1e-3);
    try testing.expect(hit.normal.eqlApprox(Vec3.init(0, 1, 0), 1e-4));
    try testing.expectEqual(material.concrete, hit.mat);
    try testing.expect(hit.body.eql(id));
}

test "a ray that misses returns nothing" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(w.gpa);

    try testing.expect(trace(&w, Vec3.init(50, 50, 50), Vec3.init(0, 1, 0), 100) == null);
    // Pointing away from the geometry.
    try testing.expect(trace(&w, Vec3.init(0.2, 0.2, 5), Vec3.init(0, 0, 1), 100) == null);
}

test "the ray finds a hole carved through a wall" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    // A wall in the x/y plane, two voxels thick in z.
    _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(19, 19, 1), material.concrete);
    try body.refresh(w.gpa);

    const center = body.voxelCenterWorld(IVec3.init(10, 10, 0));
    const from = center.add(Vec3.init(0, 0, 3));
    const dir = Vec3.init(0, 0, -1);

    // Before carving: the wall is hit.
    try testing.expect(trace(&w, from, dir, 100) != null);

    // After carving a hole straight through: nothing left to hit.
    _ = w.carveSphere(center, 4.0 * config.voxel_size);
    try body.refresh(w.gpa);
    try testing.expect(trace(&w, from, dir, 100) == null);
}

test "raymarch respects the body transform" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.dynamic);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(w.gpa);
    body.pos = Vec3.init(20, 0, 0);

    // The body has moved, so a ray down the old position must miss and a ray
    // down the new one must hit.
    try testing.expect(trace(&w, Vec3.init(0.2, 10, 0.2), Vec3.init(0, -1, 0), 100) == null);
    try testing.expect(trace(&w, Vec3.init(20, 10, 0), Vec3.init(0, -1, 0), 100) != null);
}

test "max distance is honoured" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(w.gpa);

    const ro = Vec3.init(0.2, 10, 0.2);
    const dir = Vec3.init(0, -1, 0);
    try testing.expect(trace(&w, ro, dir, 100) != null);
    // The slab top is ~9.6 m away; a 5 m limit must not reach it.
    try testing.expect(trace(&w, ro, dir, 5) == null);
}

test "render fills every pixel" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(19, 9, 19), material.concrete);
    try body.refresh(w.gpa);

    var fb = try Framebuffer.init(testing.allocator, 64, 36);
    defer fb.deinit(testing.allocator);
    @memset(fb.pixels, 0xdeadbeef);

    render(&w, .{ .pos = Vec3.init(1, 2, 6), .yaw = 0, .pitch = -0.3 }, fb, .default);

    var solid_pixels: u32 = 0;
    for (fb.pixels) |p| {
        try testing.expect(p != 0xdeadbeef); // every pixel written
        try testing.expect(p <= 0xffffff); // no stray high bits
        if (p != 0) solid_pixels += 1;
    }
    try testing.expect(solid_pixels > 0);
}

test "pick returns the point under the crosshair" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(19, 19, 1), material.concrete);
    try body.refresh(w.gpa);

    // Looking straight down -Z at the wall.
    const cam = Camera{ .pos = Vec3.init(1.0, 1.0, 4.0), .yaw = 0, .pitch = 0 };
    const p = pick(&w, cam, 100).?;
    try testing.expect(p.hit.body.eql(id));
    // The wall's front face is at z = 0.2, so the pick point is on it.
    try testing.expectApproxEqAbs(@as(f32, 0.2), p.point.z, 1e-2);
}
