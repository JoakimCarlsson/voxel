//! Regenerate the committed golden reference image.
//!
//! Renders `render/golden.zig`'s scene offscreen and writes it as a binary PPM.
//! `make golden` runs this and overwrites
//! `engine/src/render/testdata/reference.ppm`; with a path argument it writes
//! there instead, which is how a candidate image is inspected before it
//! replaces the reference.
//!
//! Needs a Vulkan driver. There is no image without one, and the failure says
//! so rather than writing an empty file.
//!
//! Arguments:
//!
//!   [path]  where to write the PPM (default: the committed reference)
const std = @import("std");
const v = @import("voxel");

/// Where the reference lives, relative to the repository root.
const default_path = "engine/src/render/testdata/reference.ppm";

/// Render the reference scene and write it out.
///
/// Errors: whatever `golden.capture` returns, and the file write.
pub fn main(init: std.process.Init.Minimal) !void {
    var debug_allocator: std.heap.DebugAllocator(.{}) = .init;
    defer _ = debug_allocator.deinit();
    const gpa = debug_allocator.allocator();

    var threaded: std.Io.Threaded = .init(gpa, .{
        .environ = init.environ,
        .argv0 = .init(init.args),
    });
    defer threaded.deinit();
    const io = threaded.io();

    const path = try destination(gpa, init.args);
    defer gpa.free(path);

    var image = v.golden.capture(gpa) catch |err| {
        var buf: [256]u8 = undefined;
        std.debug.print("cannot render the reference: {s}\n", .{v.Gpu.describeError(err, &buf)});
        return err;
    };
    defer image.deinit();

    var bytes: std.Io.Writer.Allocating = .init(gpa);
    defer bytes.deinit();
    try v.offscreen.writePpm(image, &bytes.writer);

    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = bytes.written() });
    std.debug.print("wrote {s} ({d}x{d})\n", .{ path, image.width, image.height });
}

/// The first argument after argv[0], or `default_path`. Owned by the caller.
fn destination(gpa: std.mem.Allocator, args: std.process.Args) ![]u8 {
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next();
    const given = it.next() orelse return gpa.dupe(u8, default_path);
    return gpa.dupe(u8, given);
}
