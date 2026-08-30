//! A 3-vector of signed integers: a voxel coordinate, a chunk coordinate or a
//! lattice offset. Unbounded in every direction, including negative.
//!
//! `extern struct`, so the layout is guaranteed where one is written to a file
//! or handed to a GPU.
const std = @import("std");
const Vec3 = @import("vec3.zig").Vec3;

pub const IVec3 = extern struct {
    x: i32 = 0,
    y: i32 = 0,
    z: i32 = 0,

    pub const zero: IVec3 = .{};

    pub fn init(x: i32, y: i32, z: i32) IVec3 {
        return .{ .x = x, .y = y, .z = z };
    }
    pub fn add(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = a.x + b.x, .y = a.y + b.y, .z = a.z + b.z };
    }
    pub fn sub(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = a.x - b.x, .y = a.y - b.y, .z = a.z - b.z };
    }
    pub fn eql(a: IVec3, b: IVec3) bool {
        return a.x == b.x and a.y == b.y and a.z == b.z;
    }
    pub fn toVec3(a: IVec3) Vec3 {
        return .{
            .x = @floatFromInt(a.x),
            .y = @floatFromInt(a.y),
            .z = @floatFromInt(a.z),
        };
    }
    pub fn min(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = @min(a.x, b.x), .y = @min(a.y, b.y), .z = @min(a.z, b.z) };
    }
    pub fn max(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = @max(a.x, b.x), .y = @max(a.y, b.y), .z = @max(a.z, b.z) };
    }
};
