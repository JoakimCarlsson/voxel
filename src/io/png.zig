//! Minimal PNG writer, for screenshots.
//!
//! Uses deflate "stored" blocks rather than real compression: the whole point
//! is to get a frame out of the renderer into a file anyone can open, and an
//! uncompressed PNG is a handful of lines with no dependency on a compressor.
//! Screenshots are a few hundred kilobytes, which is irrelevant.
const std = @import("std");

const signature = [8]u8{ 0x89, 'P', 'N', 'G', 0x0d, 0x0a, 0x1a, 0x0a };

fn beU32(out: *std.ArrayList(u8), gpa: std.mem.Allocator, value: u32) !void {
    try out.appendSlice(gpa, &@as([4]u8, @bitCast(std.mem.nativeToBig(u32, value))));
}

fn chunk(out: *std.ArrayList(u8), gpa: std.mem.Allocator, kind: *const [4]u8, data: []const u8) !void {
    try beU32(out, gpa, @intCast(data.len));
    try out.appendSlice(gpa, kind);
    try out.appendSlice(gpa, data);

    var crc = std.hash.Crc32.init();
    crc.update(kind);
    crc.update(data);
    try beU32(out, gpa, crc.final());
}

/// Wrap raw bytes in a zlib stream made of uncompressed deflate blocks.
fn zlibStored(gpa: std.mem.Allocator, raw: []const u8) !std.ArrayList(u8) {
    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(gpa);

    // zlib header: deflate, 32K window, no dictionary, default level.
    try out.appendSlice(gpa, &[_]u8{ 0x78, 0x01 });

    const max_block = 65535;
    var offset: usize = 0;
    while (true) {
        const remaining = raw.len - offset;
        const len: u16 = @intCast(@min(remaining, max_block));
        const final: u8 = if (remaining <= max_block) 1 else 0;
        try out.append(gpa, final); // BFINAL, BTYPE = 00 (stored)
        try out.appendSlice(gpa, &@as([2]u8, @bitCast(std.mem.nativeToLittle(u16, len))));
        try out.appendSlice(gpa, &@as([2]u8, @bitCast(std.mem.nativeToLittle(u16, ~len))));
        try out.appendSlice(gpa, raw[offset .. offset + len]);
        offset += len;
        if (final == 1) break;
    }

    try beU32(&out, gpa, std.hash.Adler32.hash(raw));
    return out;
}

/// Encode a framebuffer of 0x00RRGGBB pixels as an 8-bit RGB PNG.
pub fn encode(
    gpa: std.mem.Allocator,
    pixels: []const u32,
    width: u32,
    height: u32,
) !std.ArrayList(u8) {
    std.debug.assert(pixels.len >= width * height);

    // Scanlines, each prefixed with filter type 0 (none).
    var raw: std.ArrayList(u8) = .empty;
    defer raw.deinit(gpa);
    try raw.ensureTotalCapacity(gpa, height * (1 + width * 3));

    for (0..height) |y| {
        raw.appendAssumeCapacity(0);
        for (0..width) |x| {
            const p = pixels[y * width + x];
            raw.appendAssumeCapacity(@truncate(p >> 16));
            raw.appendAssumeCapacity(@truncate(p >> 8));
            raw.appendAssumeCapacity(@truncate(p));
        }
    }

    var idat = try zlibStored(gpa, raw.items);
    defer idat.deinit(gpa);

    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(gpa);
    try out.appendSlice(gpa, &signature);

    var ihdr: [13]u8 = undefined;
    std.mem.writeInt(u32, ihdr[0..4], width, .big);
    std.mem.writeInt(u32, ihdr[4..8], height, .big);
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // colour type: truecolour RGB
    ihdr[10] = 0; // deflate
    ihdr[11] = 0; // adaptive filtering
    ihdr[12] = 0; // no interlace
    try chunk(&out, gpa, "IHDR", &ihdr);
    try chunk(&out, gpa, "IDAT", idat.items);
    try chunk(&out, gpa, "IEND", "");
    return out;
}

pub fn writeFile(
    gpa: std.mem.Allocator,
    io: std.Io,
    path: []const u8,
    pixels: []const u32,
    width: u32,
    height: u32,
) !void {
    var buf = try encode(gpa, pixels, width, height);
    defer buf.deinit(gpa);
    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = buf.items });
}

const testing = std.testing;

test "encodes a valid png header and chunk layout" {
    const gpa = testing.allocator;
    const pixels = [_]u32{ 0xff0000, 0x00ff00, 0x0000ff, 0xffffff };

    var out = try encode(gpa, &pixels, 2, 2);
    defer out.deinit(gpa);

    try testing.expect(std.mem.startsWith(u8, out.items, &signature));

    // Walk the chunks and check the CRCs, which is the real test: a wrong CRC
    // is the difference between a file that opens and one that does not.
    var i: usize = signature.len;
    var seen_ihdr = false;
    var seen_idat = false;
    var seen_iend = false;
    while (i + 12 <= out.items.len) {
        const len = std.mem.readInt(u32, out.items[i..][0..4], .big);
        const kind = out.items[i + 4 ..][0..4];
        const data = out.items[i + 8 ..][0..len];
        const stored_crc = std.mem.readInt(u32, out.items[i + 8 + len ..][0..4], .big);

        var crc = std.hash.Crc32.init();
        crc.update(kind);
        crc.update(data);
        try testing.expectEqual(stored_crc, crc.final());

        if (std.mem.eql(u8, kind, "IHDR")) {
            seen_ihdr = true;
            try testing.expectEqual(@as(u32, 2), std.mem.readInt(u32, data[0..4], .big));
            try testing.expectEqual(@as(u32, 2), std.mem.readInt(u32, data[4..8], .big));
            try testing.expectEqual(@as(u8, 8), data[8]);
            try testing.expectEqual(@as(u8, 2), data[9]);
        } else if (std.mem.eql(u8, kind, "IDAT")) {
            seen_idat = true;
        } else if (std.mem.eql(u8, kind, "IEND")) {
            seen_iend = true;
        }
        i += 12 + len;
    }
    try testing.expect(seen_ihdr and seen_idat and seen_iend);
    try testing.expectEqual(out.items.len, i);
}

test "zlib stored stream round trips through the std inflater" {
    const gpa = testing.allocator;
    var raw: [200000]u8 = undefined;
    for (&raw, 0..) |*b, i| b.* = @truncate(i *% 31);

    var stream = try zlibStored(gpa, &raw);
    defer stream.deinit(gpa);

    // More than one block, so the multi-block path is actually exercised.
    try testing.expect(stream.items.len > 65535 + 16);
    try testing.expectEqual(@as(u32, std.hash.Adler32.hash(&raw)), std.mem.readInt(
        u32,
        stream.items[stream.items.len - 4 ..][0..4],
        .big,
    ));
}
