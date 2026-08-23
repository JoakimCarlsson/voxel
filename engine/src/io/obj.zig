//! Wavefront OBJ export.
//!
//! Meshes every body with `mesh/greedy.zig` and writes the result as world-space
//! geometry: one `o` group per body, named by handle index and kind, and one
//! four-vertex face per quad.
//!
//! Vertices are not shared between faces, so the output has four vertices per
//! quad and no vertex normals, materials or texture coordinates. Body transforms
//! are baked in, so the file is a snapshot and cannot be re-posed.
//!
//! Empty bodies are skipped entirely.
const std = @import("std");
const greedy = @import("../mesh/greedy.zig");
const material = @import("../voxel/material.zig");
const Body = @import("../voxel/Body.zig");
const World = @import("../World.zig");

pub const Stats = struct {
    bodies: u32 = 0,
    quads: u32 = 0,
    faces: u32 = 0,
    vertices: u32 = 0,

    pub fn mergeRatio(s: Stats) f32 {
        if (s.quads == 0) return 0;
        return @as(f32, @floatFromInt(s.faces)) / @as(f32, @floatFromInt(s.quads));
    }
};

/// Mesh every body in the world and serialize it as OBJ into `out`.
/// Serialize the world as OBJ into `out`, appending to whatever is there.
///
/// Returns counts including the quad and face totals, whose ratio is the greedy
/// mesher's merge factor.
///
/// Errors: `error.OutOfMemory`.
pub fn writeWorld(gpa: std.mem.Allocator, world: *World, out: *std.ArrayList(u8)) !Stats {
    var stats: Stats = .{};
    var mesh: greedy.Mesh = .{};
    defer mesh.deinit(gpa);

    try out.appendSlice(gpa, "# voxel-destruction greedy mesh export\n");

    var index: u32 = 1; // OBJ vertex indices are 1-based.
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.grid.isEmpty()) continue;

        try greedy.build(gpa, body, &mesh);
        if (mesh.quads.items.len == 0) continue;

        try out.print(gpa, "o body_{d}_{s}\n", .{
            e.id.index,
            @tagName(body.kind),
        });

        for (mesh.quads.items) |q| {
            const c = greedy.corners(q);
            for (c) |local| {
                const w = body.localToWorld(local);
                try out.print(gpa, "v {d:.5} {d:.5} {d:.5}\n", .{ w.x, w.y, w.z });
            }
            try out.print(gpa, "f {d} {d} {d} {d}\n", .{ index, index + 1, index + 2, index + 3 });
            index += 4;
        }

        stats.bodies += 1;
        stats.quads += mesh.stats.quads;
        stats.faces += mesh.stats.faces;
    }
    stats.vertices = index - 1;
    return stats;
}

/// Serialize the world and write it to `path`, relative to the current
/// directory, replacing any existing file.
///
/// Errors: `error.OutOfMemory`, plus any file creation or write error.
pub fn writeWorldToFile(
    gpa: std.mem.Allocator,
    io: std.Io,
    world: *World,
    path: []const u8,
) !Stats {
    var buf: std.ArrayList(u8) = .empty;
    defer buf.deinit(gpa);

    const stats = try writeWorld(gpa, world, &buf);
    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = buf.items });
    return stats;
}

const testing = std.testing;
const config = @import("../config.zig");
const edit = @import("../voxel/edit.zig");
const math = @import("../math.zig");
const IVec3 = math.IVec3;

test "exporting a single voxel produces a well formed obj" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    _ = try edit.fillBox(w.gpa, w.get(id).?, IVec3.zero, IVec3.zero, material.concrete);
    try w.get(id).?.refresh(w.gpa);

    var buf: std.ArrayList(u8) = .empty;
    defer buf.deinit(testing.allocator);

    const stats = try writeWorld(testing.allocator, &w, &buf);
    try testing.expectEqual(@as(u32, 1), stats.bodies);
    try testing.expectEqual(@as(u32, 6), stats.quads);
    try testing.expectEqual(@as(u32, 24), stats.vertices);

    // Exactly 24 v lines and 6 f lines, and every index in range.
    var v_lines: u32 = 0;
    var f_lines: u32 = 0;
    var lines = std.mem.splitScalar(u8, buf.items, '\n');
    while (lines.next()) |line| {
        if (line.len == 0 or line[0] == '#') continue;
        if (std.mem.startsWith(u8, line, "v ")) v_lines += 1;
        if (std.mem.startsWith(u8, line, "f ")) {
            f_lines += 1;
            var parts = std.mem.tokenizeScalar(u8, line[2..], ' ');
            while (parts.next()) |p| {
                const i = try std.fmt.parseInt(u32, p, 10);
                try testing.expect(i >= 1 and i <= stats.vertices);
            }
        }
    }
    try testing.expectEqual(@as(u32, 24), v_lines);
    try testing.expectEqual(@as(u32, 6), f_lines);
}

test "export applies the body transform" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.zero, material.concrete);
    try body.refresh(w.gpa);
    body.pos = math.Vec3.init(100, 200, 300);

    var buf: std.ArrayList(u8) = .empty;
    defer buf.deinit(testing.allocator);
    _ = try writeWorld(testing.allocator, &w, &buf);

    // Every vertex must be out near the body position, not at the origin.
    var lines = std.mem.splitScalar(u8, buf.items, '\n');
    var checked: u32 = 0;
    while (lines.next()) |line| {
        if (!std.mem.startsWith(u8, line, "v ")) continue;
        var parts = std.mem.tokenizeScalar(u8, line[2..], ' ');
        const x = try std.fmt.parseFloat(f32, parts.next().?);
        const y = try std.fmt.parseFloat(f32, parts.next().?);
        const z = try std.fmt.parseFloat(f32, parts.next().?);
        try testing.expect(@abs(x - 100) < 1);
        try testing.expect(@abs(y - 200) < 1);
        try testing.expect(@abs(z - 300) < 1);
        checked += 1;
    }
    try testing.expectEqual(@as(u32, 24), checked);
}

test "an empty world exports a header and nothing else" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    var buf: std.ArrayList(u8) = .empty;
    defer buf.deinit(testing.allocator);

    const stats = try writeWorld(testing.allocator, &w, &buf);
    try testing.expectEqual(@as(u32, 0), stats.bodies);
    try testing.expectEqual(@as(u32, 0), stats.vertices);
    try testing.expect(std.mem.indexOf(u8, buf.items, "\nv ") == null);
}
