//! Build for the game and its tools.
//!
//! The engine is a package under `engine/`, depended on by path. It has its own
//! `build.zig` and builds and tests without this file; everything here is a
//! consumer of it.
//!
//! Two engine instances are requested, differing only in `-Dprofile`. The
//! benchmark needs the fine-grained counters and the demo must not pay for
//! them, and each instance carries its own `game` module because a module
//! cannot be shared between two engine builds.
//!
//! Options:
//!
//!   -Doptimize=  ReleaseFast by default
//!   -Dprofile=   compile the fine-grained per-voxel counters into the demo
//!   -Dglslc=     path to the shader compiler, forwarded to the engine
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    // Declared by hand rather than with `standardOptimizeOption`: passing that
    // a `preferred_optimize_mode` makes it swap `-Doptimize=` for `-Drelease`,
    // which silently breaks the flag everyone already types.
    const optimize = b.option(
        std.builtin.OptimizeMode,
        "optimize",
        "Prioritize performance, safety, or binary size (default: ReleaseFast)",
    ) orelse .ReleaseFast;

    const profile = b.option(
        bool,
        "profile",
        "Compile per-voxel profiling counters into the main executable",
    ) orelse false;

    const glslc = b.option(
        []const u8,
        "glslc",
        "Path to the glslc shader compiler, when it is somewhere the search would not look",
    );

    // -- engine, two flavours ------------------------------------------------

    const engine = engineModule(b, target, optimize, profile, glslc);

    // Benchmarks are meaningless in Debug and useless without the fine
    // counters, so the bench build pins both rather than trusting flags.
    const engine_bench = engineModule(b, target, .ReleaseFast, true, glslc);

    // -- game module ---------------------------------------------------------
    //
    // The game imports the engine; the engine cannot import the game, because
    // the engine package does not declare it as a dependency. That is a
    // compile error, not a convention.

    const game = gameModule(b, target, optimize, engine);
    const game_bench = gameModule(b, target, .ReleaseFast, engine_bench);

    // -- the demo ------------------------------------------------------------

    const exe = b.addExecutable(.{
        .name = "voxel-destruction",
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{
                .{ .name = "voxel", .module = engine },
                .{ .name = "game", .module = game },
            },
        }),
    });
    linkPlatform(target, exe.root_module);
    b.installArtifact(exe);

    const run_cmd = b.addRunArtifact(exe);
    run_cmd.step.dependOn(b.getInstallStep());
    if (b.args) |args| run_cmd.addArgs(args);
    const run_step = b.step("run", "Run the interactive demo (window)");
    run_step.dependOn(&run_cmd.step);

    // -- benchmarks ----------------------------------------------------------

    const bench = b.addExecutable(.{
        .name = "bench",
        .root_module = b.createModule(.{
            .root_source_file = b.path("../tools/bench.zig"),
            .target = target,
            .optimize = .ReleaseFast,
            .imports = &.{
                .{ .name = "voxel", .module = engine_bench },
                .{ .name = "game", .module = game_bench },
            },
        }),
    });
    linkPlatform(target, bench.root_module);
    b.installArtifact(bench);

    const bench_cmd = b.addRunArtifact(bench);
    if (b.args) |args| bench_cmd.addArgs(args);
    const bench_step = b.step(
        "bench",
        "Run benchmark scenes with profiling (ReleaseFast, fine counters on)",
    );
    bench_step.dependOn(&bench_cmd.step);

    // -- tests ---------------------------------------------------------------
    //
    // Built from the engine package's module, so `zig build test` here covers
    // both sides. The engine can also be tested alone with `zig build test`
    // from `engine/`, which is what keeps it honestly standalone.

    const test_step = b.step("test", "Run tests");
    const engine_tests = b.addTest(.{ .root_module = engine });
    test_step.dependOn(&b.addRunArtifact(engine_tests).step);

    // Again with the fine counters compiled in, so the instrumented build
    // cannot rot: it is easy to add a counter that only breaks there.
    const profiled_tests = b.addTest(.{ .root_module = engine_bench });
    const test_profiled_step = b.step("test-profiled", "Run tests with profiling counters enabled");
    test_profiled_step.dependOn(&b.addRunArtifact(profiled_tests).step);
    test_step.dependOn(test_profiled_step);

    // The game's own tests: the scenes are the thing a silent change to the
    // engine would break without any engine test noticing.
    const game_tests = b.addTest(.{ .root_module = game });
    test_step.dependOn(&b.addRunArtifact(game_tests).step);
}

/// The engine package, instantiated for one set of options.
///
/// `glslc` is forwarded only when it was given, so the engine's own four-place
/// search still runs when it was not.
fn engineModule(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    profile: bool,
    glslc: ?[]const u8,
) *std.Build.Module {
    return engineDep(b, target, optimize, profile, glslc).module("voxel");
}

fn engineDep(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    profile: bool,
    glslc: ?[]const u8,
) *std.Build.Dependency {
    return if (glslc) |path| b.dependency("voxel", .{
        .target = target,
        .optimize = optimize,
        .profile = profile,
        .glslc = path,
    }) else b.dependency("voxel", .{
        .target = target,
        .optimize = optimize,
        .profile = profile,
    });
}

/// The game module, bound to one engine instance.
fn gameModule(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    engine: *std.Build.Module,
) *std.Build.Module {
    const game = b.createModule(.{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    game.addImport("voxel", engine);
    return game;
}

/// The window is raw Win32: no GLFW and no SDL.
///
/// Vulkan is not linked either. `vk.Lib` loads `vulkan-1.dll` at run time, so a
/// machine with no Vulkan produces a clear startup error instead of an
/// executable that will not start.
fn linkPlatform(target: std.Build.ResolvedTarget, module: *std.Build.Module) void {
    if (target.result.os.tag != .windows) return;
    module.linkSystemLibrary("user32", .{});
}
