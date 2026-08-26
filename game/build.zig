//! Build for the game and its tools.
//!
//! The engine is a package under `engine/`, depended on by path. It has its own
//! `build.zig` and builds and tests without this file; everything here is a
//! consumer of it.
//!
//! Two engine instances are requested. The benchmark needs the fine-grained
//! counters and must not carry the debug geometry API; the demo is the reverse.
//! Each instance carries its own `game` module because a module cannot be
//! shared between two engine builds.
//!
//! Options:
//!
//!   -Doptimize=  ReleaseFast by default. Declared by hand, not through
//!                `standardOptimizeOption`.
//!   -Dprofile=   compile the fine-grained per-voxel counters into the demo
//!   -Ddebug_draw= compile the debug geometry API into the demo (default: true).
//!                The benchmark is always built without it, so `make bench`
//!                measures a frame that has none.
//!   -Dglslc=     path to the shader compiler, forwarded to the engine
//!
//! Steps:
//!
//!   run    the interactive demo
//!   bench  the benchmark scenes, pinned to ReleaseFast with the fine counters
//!          on whatever the flags say
//!   golden regenerate the committed golden reference image
//!   test   the engine's tests, those same tests again with the counters
//!          compiled in, and the game's own
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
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

    const debug_draw = b.option(
        bool,
        "debug_draw",
        "Compile the debug geometry API into the demo (default: true)",
    ) orelse true;

    const engine = engineModule(b, target, optimize, profile, debug_draw, glslc);
    const engine_bench = engineModule(b, target, .ReleaseFast, true, false, glslc);

    const game = gameModule(b, target, optimize, engine);
    const game_bench = gameModule(b, target, .ReleaseFast, engine_bench);

    addDemo(b, target, optimize, engine, game);
    addBench(b, target, engine_bench, game_bench);
    addGolden(b, target, optimize, engine);
    addTests(b, engine, engine_bench, game);
}

/// Install the demo executable and declare the `run` step.
fn addDemo(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    engine: *std.Build.Module,
    game: *std.Build.Module,
) void {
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
}

/// Install the benchmark executable and declare the `bench` step.
///
/// Pinned to ReleaseFast against the counter-enabled engine, ignoring
/// `-Doptimize` and `-Dprofile`.
fn addBench(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    engine_bench: *std.Build.Module,
    game_bench: *std.Build.Module,
) void {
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
}

/// Declare the `golden` step, which rewrites the committed reference image.
///
/// Needs a Vulkan driver, so it is a step a human runs deliberately and never
/// something `test` depends on.
fn addGolden(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    engine: *std.Build.Module,
) void {
    const exe = b.addExecutable(.{
        .name = "golden",
        .root_module = b.createModule(.{
            .root_source_file = b.path("../tools/golden.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{.{ .name = "voxel", .module = engine }},
        }),
    });
    linkPlatform(target, exe.root_module);

    const cmd = b.addRunArtifact(exe);
    cmd.setCwd(b.path(".."));
    if (b.args) |args| cmd.addArgs(args);
    const step = b.step("golden", "Re-render the committed golden reference image");
    step.dependOn(&cmd.step);
}

/// Declare the `test` step, and `test-profiled` which it depends on.
///
/// `test` runs three suites: the engine's tests, the same tests against the
/// counter-enabled engine, and the game's own.
fn addTests(
    b: *std.Build,
    engine: *std.Build.Module,
    engine_bench: *std.Build.Module,
    game: *std.Build.Module,
) void {
    const test_step = b.step("test", "Run tests");
    const engine_tests = b.addTest(.{ .root_module = engine });
    test_step.dependOn(&b.addRunArtifact(engine_tests).step);

    const profiled_tests = b.addTest(.{ .root_module = engine_bench });
    const test_profiled_step = b.step("test-profiled", "Run tests with profiling counters enabled");
    test_profiled_step.dependOn(&b.addRunArtifact(profiled_tests).step);
    test_step.dependOn(test_profiled_step);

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
    debug_draw: bool,
    glslc: ?[]const u8,
) *std.Build.Module {
    return engineDep(b, target, optimize, profile, debug_draw, glslc).module("voxel");
}

fn engineDep(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    profile: bool,
    debug_draw: bool,
    glslc: ?[]const u8,
) *std.Build.Dependency {
    return if (glslc) |path| b.dependency("voxel", .{
        .target = target,
        .optimize = optimize,
        .profile = profile,
        .debug_draw = debug_draw,
        .glslc = path,
    }) else b.dependency("voxel", .{
        .target = target,
        .optimize = optimize,
        .profile = profile,
        .debug_draw = debug_draw,
    });
}

/// The game module, bound to one engine instance.
///
/// The dependency only goes this way: the engine package does not declare the
/// game, so an engine module that tried to import it would not compile.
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
