//! Shared binary format helpers for engine assets.
const std = @import("std");
const core = @import("core");

pub const prefab_magic = "VPFB";
pub const level_magic = "VLVL";
pub const version: u16 = 1;
pub const endian: u16 = 0x1234;
pub const no_parent = std.math.maxInt(u32);
const compression_min_payload = 256;
const compression_margin = 16;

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

pub const AssetEncoding = enum(u8) {
    raw,
    deflate_zlib,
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
    InvalidEncoding,
    InvalidCompressedPayload,
    InvalidPayloadSize,
    ExtraBytes,
};

pub const Header = struct {
    a: u32,
    b: u32,
    c: u32,
};

pub const DecodedAsset = struct {
    header: Header,
    reader: Reader,
    owned_payload: []u8 = &.{},

    pub fn deinit(self: *DecodedAsset, gpa: std.mem.Allocator) void {
        gpa.free(self.owned_payload);
        self.* = undefined;
    }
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

pub fn writeAsset(out: *std.ArrayList(u8), gpa: std.mem.Allocator, magic: []const u8, header: Header, payload: []const u8) !void {
    if (payload.len < compression_min_payload) {
        try writeHeader(out, gpa, magic, header, .raw, payload, payload.len);
        return;
    }

    var compressed_writer: std.Io.Writer.Allocating = .init(gpa);
    defer compressed_writer.deinit();
    try compressed_writer.ensureTotalCapacity(4096);

    var deflate_buf: [std.compress.flate.max_window_len]u8 = undefined;
    var deflate = try std.compress.flate.Compress.init(
        &compressed_writer.writer,
        &deflate_buf,
        .zlib,
        .default,
    );
    try deflate.writer.writeAll(payload);
    try deflate.finish();

    const compressed = compressed_writer.written();
    const use_compressed = payload.len >= compression_min_payload and compressed.len + compression_margin < payload.len;
    try writeHeader(
        out,
        gpa,
        magic,
        header,
        if (use_compressed) .deflate_zlib else .raw,
        if (use_compressed) compressed else payload,
        payload.len,
    );
}

pub fn writeHeader(
    out: *std.ArrayList(u8),
    gpa: std.mem.Allocator,
    magic: []const u8,
    header: Header,
    encoding: AssetEncoding,
    stored_payload: []const u8,
    decoded_payload_size: usize,
) !void {
    try out.appendSlice(gpa, magic);
    try writeU16(out, gpa, version);
    try writeU16(out, gpa, endian);
    try writeU32(out, gpa, header.a);
    try writeU32(out, gpa, header.b);
    try writeU32(out, gpa, header.c);
    try writeU8(out, gpa, @intFromEnum(encoding));
    try writeU8(out, gpa, 0);
    try writeU16(out, gpa, 0);
    try writeU32(out, gpa, @intCast(stored_payload.len));
    try writeU32(out, gpa, @intCast(decoded_payload_size));
    try out.appendSlice(gpa, stored_payload);
}

pub fn readAsset(gpa: std.mem.Allocator, bytes: []const u8, magic: []const u8) !DecodedAsset {
    var reader: Reader = .{ .bytes = bytes };
    const header = try readHeader(&reader, magic);
    const encoding = readEnum(AssetEncoding, try reader.readU8()) catch return error.InvalidEncoding;
    if (try reader.readU8() != 0) return error.InvalidEncoding;
    if (try reader.readU16() != 0) return error.InvalidEncoding;
    const stored_payload_size = try reader.readU32();
    const decoded_payload_size = try reader.readU32();
    const stored_payload = try reader.take(stored_payload_size);
    try reader.done();

    switch (encoding) {
        .raw => {
            if (stored_payload_size != decoded_payload_size) return error.InvalidPayloadSize;
            return .{ .header = header, .reader = .{ .bytes = stored_payload } };
        },
        .deflate_zlib => {
            const decoded = try gpa.alloc(u8, decoded_payload_size);
            errdefer gpa.free(decoded);

            var compressed_reader: std.Io.Reader = .fixed(stored_payload);
            var fixed_writer: std.Io.Writer = .fixed(decoded);
            var deflate_buf: [std.compress.flate.max_window_len]u8 = undefined;
            var deflate: std.compress.flate.Decompress = .init(&compressed_reader, .zlib, &deflate_buf);
            _ = deflate.reader.streamRemaining(&fixed_writer) catch return error.InvalidCompressedPayload;
            if (compressed_reader.seek != compressed_reader.end) return error.InvalidCompressedPayload;
            if (fixed_writer.buffered().len != decoded_payload_size) return error.InvalidPayloadSize;

            return .{
                .header = header,
                .reader = .{ .bytes = decoded },
                .owned_payload = decoded,
            };
        },
    }
}

fn readHeader(reader: *Reader, magic: []const u8) Error!Header {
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

test "asset payload round trips raw bytes" {
    const gpa = std.testing.allocator;
    const payload = "tiny";
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, level_magic, .{ .a = 1, .b = 0, .c = 0 }, .raw, payload, payload.len);

    var decoded = try readAsset(gpa, bytes.items, level_magic);
    defer decoded.deinit(gpa);
    try std.testing.expectEqual(@as(u32, 1), decoded.header.a);
    try std.testing.expectEqualSlices(u8, payload, decoded.reader.bytes);
}

test "asset payload round trips deflate bytes" {
    const gpa = std.testing.allocator;
    const payload = "asset data asset data asset data asset data asset data";

    var compressed_writer: std.Io.Writer.Allocating = .init(gpa);
    defer compressed_writer.deinit();
    try compressed_writer.ensureTotalCapacity(4096);
    var deflate_buf: [std.compress.flate.max_window_len]u8 = undefined;
    var deflate = try std.compress.flate.Compress.init(&compressed_writer.writer, &deflate_buf, .zlib, .default);
    try deflate.writer.writeAll(payload);
    try deflate.finish();

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, prefab_magic, .{ .a = 1, .b = 2, .c = 3 }, .deflate_zlib, compressed_writer.written(), payload.len);

    var decoded = try readAsset(gpa, bytes.items, prefab_magic);
    defer decoded.deinit(gpa);
    try std.testing.expectEqual(@as(u32, 3), decoded.header.c);
    try std.testing.expectEqualSlices(u8, payload, decoded.reader.bytes);
}

test "asset payload rejects invalid encoding" {
    const gpa = std.testing.allocator;
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, level_magic, .{ .a = 0, .b = 0, .c = 0 }, .raw, "", 0);
    bytes.items[20] = 255;

    try std.testing.expectError(error.InvalidEncoding, readAsset(gpa, bytes.items, level_magic));
}

test "asset payload rejects truncated compressed data" {
    const gpa = std.testing.allocator;
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, prefab_magic, .{ .a = 0, .b = 0, .c = 0 }, .deflate_zlib, "bad", 32);

    try std.testing.expectError(error.InvalidCompressedPayload, readAsset(gpa, bytes.items, prefab_magic));
}

test "asset payload rejects trailing compressed data" {
    const gpa = std.testing.allocator;
    const payload = "asset data asset data asset data asset data asset data";

    var compressed_writer: std.Io.Writer.Allocating = .init(gpa);
    defer compressed_writer.deinit();
    try compressed_writer.ensureTotalCapacity(4096);
    var deflate_buf: [std.compress.flate.max_window_len]u8 = undefined;
    var deflate = try std.compress.flate.Compress.init(&compressed_writer.writer, &deflate_buf, .zlib, .default);
    try deflate.writer.writeAll(payload);
    try deflate.finish();
    try compressed_writer.writer.writeByte(0);

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, prefab_magic, .{ .a = 0, .b = 0, .c = 0 }, .deflate_zlib, compressed_writer.written(), payload.len);

    try std.testing.expectError(error.InvalidCompressedPayload, readAsset(gpa, bytes.items, prefab_magic));
}

test "asset payload rejects decoded size mismatch" {
    const gpa = std.testing.allocator;
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, level_magic, .{ .a = 0, .b = 0, .c = 0 }, .raw, "abc", 4);

    try std.testing.expectError(error.InvalidPayloadSize, readAsset(gpa, bytes.items, level_magic));
}

test "asset payload rejects trailing bytes" {
    const gpa = std.testing.allocator;
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeHeader(&bytes, gpa, level_magic, .{ .a = 0, .b = 0, .c = 0 }, .raw, "", 0);
    try bytes.append(gpa, 0);

    try std.testing.expectError(error.ExtraBytes, readAsset(gpa, bytes.items, level_magic));
}
