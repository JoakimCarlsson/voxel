const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    // The engine. Everything lives here; main.zig is only a driver.
    const engine = b.addModule("voxel", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });

    const exe = b.addExecutable(.{
        .name = "voxel-destruction",
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{.{ .name = "voxel", .module = engine }},
        }),
    });
    // The window is raw Win32: no GLFW, no SDL, no Vulkan SDK.
    if (target.result.os.tag == .windows) {
        exe.root_module.linkSystemLibrary("user32", .{});
        exe.root_module.linkSystemLibrary("gdi32", .{});
        engine.linkSystemLibrary("user32", .{});
        engine.linkSystemLibrary("gdi32", .{});
    }

    b.installArtifact(exe);

    const run_cmd = b.addRunArtifact(exe);
    run_cmd.step.dependOn(b.getInstallStep());
    if (b.args) |args| run_cmd.addArgs(args);
    const run_step = b.step("run", "Run the demo scenario");
    run_step.dependOn(&run_cmd.step);

    const engine_tests = b.addTest(.{ .root_module = engine });
    const test_step = b.step("test", "Run tests");
    test_step.dependOn(&b.addRunArtifact(engine_tests).step);
}
