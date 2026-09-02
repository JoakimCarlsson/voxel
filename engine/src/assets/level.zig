//! Binary level asset documents.
const std = @import("std");
const core = @import("core");

const format = @import("format.zig");
const Transform = core.math.Transform;

pub const PlacedPrefab = struct {
    prefab_path: []const u8,
    name: []const u8,
    transform: Transform = .identity,
};

pub const Level = struct {
    source_path: []const u8 = "",
    prefabs: []const PlacedPrefab = &.{},

    pub fn deinit(self: *Level, gpa: std.mem.Allocator) void {
        gpa.free(self.source_path);
        for (self.prefabs) |placed| {
            gpa.free(placed.prefab_path);
            gpa.free(placed.name);
        }
        gpa.free(self.prefabs);
        self.* = undefined;
    }

    pub fn load(gpa: std.mem.Allocator, io: std.Io, path: []const u8) !Level {
        const bytes = try std.Io.Dir.cwd().readFileAlloc(io, path, gpa, .limited(16 << 20));
        defer gpa.free(bytes);
        var loaded = try parse(gpa, bytes);
        errdefer loaded.deinit(gpa);
        loaded.source_path = try gpa.dupe(u8, path);
        return loaded;
    }
};

pub fn parse(gpa: std.mem.Allocator, bytes: []const u8) !Level {
    var asset = try format.readAsset(gpa, bytes, format.level_magic);
    defer asset.deinit(gpa);
    const header = asset.header;
    var reader = asset.reader;
    if (header.b != 0 or header.c != 0) return error.InvalidBody;

    const prefabs = try gpa.alloc(PlacedPrefab, header.a);
    errdefer gpa.free(prefabs);
    var level: Level = .{ .prefabs = prefabs };
    errdefer level.deinit(gpa);
    @memset(prefabs, .{ .prefab_path = "", .name = "" });

    for (prefabs) |*placed| {
        placed.prefab_path = try reader.ownedString(gpa);
        placed.name = try reader.ownedString(gpa);
        placed.transform = try reader.transform();
    }
    try reader.done();
    return level;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const writer = @import("writer.zig");

test "level binary round trips placed prefab paths" {
    const gpa = testing.allocator;
    const placed = [_]PlacedPrefab{.{
        .prefab_path = "assets/prefabs/house.prefab",
        .name = "house",
    }};
    const source: Level = .{ .prefabs = &placed };

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writer.writeLevelToBytes(gpa, &bytes, source);

    var parsed = try parse(gpa, bytes.items);
    defer parsed.deinit(gpa);
    try testing.expectEqual(@as(usize, 1), parsed.prefabs.len);
    try testing.expectEqualStrings("assets/prefabs/house.prefab", parsed.prefabs[0].prefab_path);
}
