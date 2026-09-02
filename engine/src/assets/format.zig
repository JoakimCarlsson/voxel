//! Shared binary format helpers for engine assets.
const std = @import("std");
const core = @import("core");

pub const prefab_magic = "VPFB";
pub const level_magic = "VLVL";
pub const version: u16 = 1;
pub const endian: u16 = 0x1234;
pub const no_parent = std.math.maxInt(u32);

pub const BodyKind = enum(u8) {
    static,
    dynamic,
    kinematic,
    sensor,
};

pub const BodyLostPolicy = enum(u8) {
    detach,
    destroy_object,
    notify,
};

pub const Transform = core.math.Transform;
pub const IVec3 = core.math.IVec3;

pub const Error = error{
    InvalidMagic,
    UnsupportedVersion,
    WrongEndian,
    TruncatedAsset,
    InvalidParent,
    InvalidBody,
    InvalidChunk,
    InvalidEnumTag,
    InvalidRle,
    ExtraBytes,
};

pub const Reader = struct {
    bytes: []const u8,
    offset: usize = 0,

    pub fn expectMagic(self: *Reader, magic: []const u8) Error!void {
        if (self.remaining() < magic.len) return error.TruncatedAsset;
        if (!std.mem.eql(u8, self.take(magic.len) catch unreachable, magic)) return error.InvalidMagic;
    }

    pub fn remaining(self: *const Reader) usize {
        return self.bytes.len - self.offset;
    }

    pub fn done(self: *const Reader) Error!void {
        if (self.remaining() != 0) return error.ExtraBytes;
    }

    pub fn take(self: *Reader, n: usize) Error![]const u8 {
        if (self.remaining() < n) return error.TruncatedAsset;
        const out = self.bytes[self.offset..][0..n];
        self.offset += n;
        return out;
    }

    pub fn readU8(self: *Reader) Error!u8 {
        return (try self.take(1))[0];
    }

    pub fn readU16(self: *Reader) Error!u16 {
        return std.mem.readInt(u16, (try self.take(2))[0..2], .little);
    }

    pub fn readU32(self: *Reader) Error!u32 {
        return std.mem.readInt(u32, (try self.take(4))[0..4], .little);
    }

    pub fn readU64(self: *Reader) Error!u64 {
        return std.mem.readInt(u64, (try self.take(8))[0..8], .little);
    }

    pub fn readI32(self: *Reader) Error!i32 {
        return @bitCast(try self.readU32());
    }

    pub fn readF32(self: *Reader) Error!f32 {
        return @bitCast(try self.readU32());
    }

    pub fn transform(self: *Reader) Error!Transform {
        return .{
            .pos = .{ .x = try self.readF32(), .y = try self.readF32(), .z = try self.readF32() },
            .rot = .{
                .x = try self.readF32(),
                .y = try self.readF32(),
                .z = try self.readF32(),
                .w = try self.readF32(),
            },
        };
    }

    pub fn ivec3(self: *Reader) Error!IVec3 {
        return .{ .x = try self.readI32(), .y = try self.readI32(), .z = try self.readI32() };
    }

    pub fn ownedString(self: *Reader, gpa: std.mem.Allocator) ![]const u8 {
        const len = try self.readU32();
        const bytes = try self.take(len);
        return try gpa.dupe(u8, bytes);
    }
};

pub fn writeHeader(out: *std.ArrayList(u8), gpa: std.mem.Allocator, magic: []const u8, a: u32, b: u32, c: u32) !void {
    try out.appendSlice(gpa, magic);
    try writeU16(out, gpa, version);
    try writeU16(out, gpa, endian);
    try writeU32(out, gpa, a);
    try writeU32(out, gpa, b);
    try writeU32(out, gpa, c);
}

pub fn readHeader(reader: *Reader, magic: []const u8) Error!struct { a: u32, b: u32, c: u32 } {
    try reader.expectMagic(magic);
    if (try reader.readU16() != version) return error.UnsupportedVersion;
    if (try reader.readU16() != endian) return error.WrongEndian;
    return .{ .a = try reader.readU32(), .b = try reader.readU32(), .c = try reader.readU32() };
}

pub fn writeU8(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: u8) !void {
    try out.append(gpa, value);
}

pub fn writeU16(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: u16) !void {
    var buf: [2]u8 = undefined;
    std.mem.writeInt(u16, &buf, value, .little);
    try out.appendSlice(gpa, &buf);
}

pub fn writeU32(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: u32) !void {
    var buf: [4]u8 = undefined;
    std.mem.writeInt(u32, &buf, value, .little);
    try out.appendSlice(gpa, &buf);
}

pub fn writeU64(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: u64) !void {
    var buf: [8]u8 = undefined;
    std.mem.writeInt(u64, &buf, value, .little);
    try out.appendSlice(gpa, &buf);
}

pub fn writeI32(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: i32) !void {
    try writeU32(out, gpa, @bitCast(value));
}

pub fn writeF32(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: f32) !void {
    try writeU32(out, gpa, @bitCast(value));
}

pub fn writeTransform(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: Transform) !void {
    try writeF32(out, gpa, value.pos.x);
    try writeF32(out, gpa, value.pos.y);
    try writeF32(out, gpa, value.pos.z);
    try writeF32(out, gpa, value.rot.x);
    try writeF32(out, gpa, value.rot.y);
    try writeF32(out, gpa, value.rot.z);
    try writeF32(out, gpa, value.rot.w);
}

pub fn writeIVec3(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: IVec3) !void {
    try writeI32(out, gpa, value.x);
    try writeI32(out, gpa, value.y);
    try writeI32(out, gpa, value.z);
}

pub fn writeString(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: []const u8) !void {
    try writeU32(out, gpa, @intCast(value.len));
    try out.appendSlice(gpa, value);
}

pub fn readEnum(comptime E: type, tag: u8) Error!E {
    inline for (std.meta.fields(E)) |field| {
        if (field.value == tag) return @enumFromInt(tag);
    }
    return error.InvalidEnumTag;
}

test "format header rejects bad magic" {
    var reader: Reader = .{ .bytes = "NOPE" };
    try std.testing.expectError(error.InvalidMagic, reader.expectMagic(prefab_magic));
}
