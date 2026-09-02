//! Build for the whole repository: the engine, the runtime that hosts it, and
//! the game it hosts.
//!
//! The module graph below is the layer rule. `runtime` and `game` are products
//! and enter the engine through `engine/engine.zig`; the engine never names a
//! product, because it does not declare one. Adding an edge here is an
//! architectural change and belongs in the commit message.
//!
//! Options:
//!
//!   -Doptimize=  ReleaseFast by default. Declared by hand, not through
//!                `standardOptimizeOption`.
//!   -Dprofile=   compile the fine-grained per-voxel counters in, on both the
//!                host and the device, where it sets the shader's `COUNTERS`
//!                specialization constant. Off by default.
//!   -Dglslc=     path to the shader compiler, when the search would not find it
//!
//! Steps:
//!
//!   run           the interactive demo
//!   bench         the benchmark harness, headless
//!   test          the engine's tests, those same tests again with the counters
//!                 compiled in, and the game's own
//!   engine-test   the engine alone, with no product in the graph
const std = @import("std");
const builtin = @import("builtin");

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
        "Compile per-voxel profiling counters into the engine",
    ) orelse false;

    const glslc = b.option(
        []const u8,
        "glslc",
        "Path to the glslc shader compiler, when it is somewhere the search would not look",
    );

    const shaders = compileShaders(b, glslc);

    const plain = graph(b, target, optimize, profile, shaders);
    const profiled = graph(b, target, optimize, true, shaders);

    addDemo(b, target, optimize, plain);
    addBench(b, target, optimize, plain);
    addTests(b, plain, profiled);
}

/// One instantiation of every module, for one set of options.
const Graph = struct {
    /// Every engine module, in layer order, each needing its own test artifact:
    /// a module's tests are compiled only by that artifact.
    subsystems: []const *std.Build.Module,
    assets: *std.Build.Module,
    scene: *std.Build.Module,
    engine: *std.Build.Module,
    runtime: *std.Build.Module,
    game: *std.Build.Module,
    bench: *std.Build.Module,
};

/// Create every module for one set of options, wired into the layer graph.
///
/// Each module's `.imports` list is the layer rule: a module absent from
/// another's list cannot be imported from it. `core` additionally takes
/// `build_options`, which is what compiles `core/profile`'s fine-grained
/// counters in. See docs/build.md.
fn graph(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    profile: bool,
    shaders: Shaders,
) Graph {
    const opts = .{ .target = target, .optimize = optimize };
    const options = buildOptions(b, profile);

    const core = b.createModule(.{
        .root_source_file = b.path("engine/src/core/core.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{.{ .name = "build_options", .module = options }},
    });

    const platform = b.createModule(.{
        .root_source_file = b.path("engine/src/platform/platform.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{.{ .name = "core", .module = core }},
    });

    const jobs = b.createModule(.{
        .root_source_file = b.path("engine/src/jobs/jobs.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{.{ .name = "core", .module = core }},
    });

    const voxel = b.createModule(.{
        .root_source_file = b.path("engine/src/voxel/voxel.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "jobs", .module = jobs },
        },
    });

    const gpu = b.createModule(.{
        .root_source_file = b.path("engine/src/gpu/gpu.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{.{ .name = "core", .module = core }},
    });

    const assets = b.createModule(.{
        .root_source_file = b.path("engine/src/assets/assets.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "voxel", .module = voxel },
        },
    });

    const geometry = b.createModule(.{
        .root_source_file = b.path("engine/src/geometry/geometry.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "jobs", .module = jobs },
            .{ .name = "voxel", .module = voxel },
        },
    });

    const physics = b.createModule(.{
        .root_source_file = b.path("engine/src/physics/physics.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "jobs", .module = jobs },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "geometry", .module = geometry },
        },
    });

    const destruction = b.createModule(.{
        .root_source_file = b.path("engine/src/destruction/destruction.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "jobs", .module = jobs },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "geometry", .module = geometry },
            .{ .name = "physics", .module = physics },
        },
    });

    const simulation = b.createModule(.{
        .root_source_file = b.path("engine/src/simulation/simulation.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "jobs", .module = jobs },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "geometry", .module = geometry },
            .{ .name = "physics", .module = physics },
            .{ .name = "destruction", .module = destruction },
        },
    });

    const scene = b.createModule(.{
        .root_source_file = b.path("engine/src/scene/scene.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "assets", .module = assets },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "physics", .module = physics },
            .{ .name = "simulation", .module = simulation },
        },
    });

    const renderer = b.createModule(.{
        .root_source_file = b.path("engine/src/renderer/renderer.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "platform", .module = platform },
            .{ .name = "gpu", .module = gpu },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "physics", .module = physics },
            .{ .name = "simulation", .module = simulation },
        },
    });
    addShaders(renderer, shaders);

    const engine = b.createModule(.{
        .root_source_file = b.path("engine/engine.zig"),
        .target = opts.target,
        .optimize = opts.optimize,
        .imports = &.{
            .{ .name = "core", .module = core },
            .{ .name = "platform", .module = platform },
            .{ .name = "jobs", .module = jobs },
            .{ .name = "voxel", .module = voxel },
            .{ .name = "gpu", .module = gpu },
            .{ .name = "geometry", .module = geometry },
            .{ .name = "physics", .module = physics },
            .{ .name = "destruction", .module = destruction },
            .{ .name = "assets", .module = assets },
            .{ .name = "simulation", .module = simulation },
            .{ .name = "scene", .module = scene },
            .{ .name = "renderer", .module = renderer },
        },
    });
    engine.addImport("build_options", options);
    addShaders(engine, shaders);
    linkPlatform(target, engine);
    linkPlatform(target, platform);

    const runtime = b.createModule(.{
        .root_source_file = b.path("runtime/runtime.zig"),
        .target = target,
        .optimize = optimize,
    });
    runtime.addImport("engine", engine);

    const game = b.createModule(.{
        .root_source_file = b.path("game/src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    game.addImport("engine", engine);
    game.addImport("runtime", runtime);

    const bench = b.createModule(.{
        .root_source_file = b.path("bench/bench.zig"),
        .target = target,
        .optimize = optimize,
    });
    bench.addImport("engine", engine);

    const subsystems = b.allocator.dupe(*std.Build.Module, &.{
        core,   platform, jobs,        voxel,      gpu,   geometry,
        assets, physics,  destruction, simulation, scene, renderer,
        engine,
    }) catch @panic("OOM");

    return .{
        .subsystems = subsystems,
        .assets = assets,
        .scene = scene,
        .engine = engine,
        .runtime = runtime,
        .game = game,
        .bench = bench,
    };
}

/// Install the demo executable and declare the `run` step.
fn addDemo(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    g: Graph,
) void {
    const exe = b.addExecutable(.{
        .name = "voxel-destruction",
        .root_module = b.createModule(.{
            .root_source_file = b.path("runtime/main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{
                .{ .name = "engine", .module = g.engine },
                .{ .name = "runtime", .module = g.runtime },
                .{ .name = "game", .module = g.game },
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

    const export_exe = b.addExecutable(.{
        .name = "voxel-export-assets",
        .root_module = b.createModule(.{
            .root_source_file = b.path("game/src/export_assets.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{
                .{ .name = "engine", .module = g.engine },
                .{ .name = "game", .module = g.game },
            },
        }),
    });
    const export_cmd = b.addRunArtifact(export_exe);
    const export_step = b.step("export-assets", "Export demo binary assets");
    export_step.dependOn(&export_cmd.step);
}

/// Install the benchmark executable and declare the `bench` step.
///
/// The harness is a product, so it enters the engine through `engine.zig` like
/// any other. It opens a device with no surface where one is available and
/// simulates without one where it is not, so this artifact needs no window and
/// no driver.
fn addBench(
    b: *std.Build,
    target: std.Build.ResolvedTarget,
    optimize: std.builtin.OptimizeMode,
    g: Graph,
) void {
    const exe = b.addExecutable(.{
        .name = "voxel-bench",
        .root_module = b.createModule(.{
            .root_source_file = b.path("bench/main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{
                .{ .name = "engine", .module = g.engine },
                .{ .name = "bench", .module = g.bench },
            },
        }),
    });
    linkPlatform(target, exe.root_module);
    b.installArtifact(exe);

    const run_cmd = b.addRunArtifact(exe);
    if (b.args) |args| run_cmd.addArgs(args);
    const bench_step = b.step("bench", "Run the benchmark harness (headless)");
    bench_step.dependOn(&run_cmd.step);
}

/// Declare `test`, and the `engine-test` and `test-profiled` steps it builds on.
///
/// `test` runs the engine's tests, those same tests against the counter-enabled
/// engine, and the tests of each product: the runtime, the game and the
/// benchmark harness.
fn addTests(b: *std.Build, plain: Graph, profiled: Graph) void {
    const engine_step = b.step("engine-test", "Run the engine test suite alone");
    for (plain.subsystems) |module| {
        const tests = b.addTest(.{ .root_module = module });
        engine_step.dependOn(&b.addRunArtifact(tests).step);
    }

    const profiled_step = b.step("test-profiled", "Run tests with profiling counters enabled");
    for (profiled.subsystems) |module| {
        const tests = b.addTest(.{ .root_module = module });
        profiled_step.dependOn(&b.addRunArtifact(tests).step);
    }

    const runtime_tests = b.addTest(.{ .root_module = plain.runtime });
    const game_tests = b.addTest(.{ .root_module = plain.game });
    const bench_tests = b.addTest(.{ .root_module = plain.bench });

    const test_step = b.step("test", "Run tests");
    test_step.dependOn(engine_step);
    test_step.dependOn(profiled_step);
    test_step.dependOn(&b.addRunArtifact(runtime_tests).step);
    test_step.dependOn(&b.addRunArtifact(game_tests).step);
    test_step.dependOn(&b.addRunArtifact(bench_tests).step);
}

const Shaders = struct {
    raymarch: std.Build.LazyPath,
    composite: std.Build.LazyPath,
};

/// Compile the compute shaders to SPIR-V with `glslc`, the one external tool
/// this project needs.
///
/// `override` is `-Dglslc=`, for a compiler somewhere none of the searches
/// would look.
fn compileShaders(b: *std.Build, override: ?[]const u8) Shaders {
    const glslc = findGlslc(b, override);
    return .{
        .raymarch = compileShader(b, glslc, "shaders/raymarch.comp", "raymarch.spv"),
        .composite = compileShader(b, glslc, "shaders/composite.comp", "composite.spv"),
    };
}

/// Compile one shader.
///
/// The target environment matches the instance version the Vulkan backend asks
/// for. A null `glslc` means the search found nothing: the command is still
/// created, but ordered behind a failing step so the reader gets
/// `missing_glslc_message` rather than the operating system's `FileNotFound` on
/// a command they never typed.
fn compileShader(
    b: *std.Build,
    glslc: ?[]const u8,
    src: []const u8,
    out: []const u8,
) std.Build.LazyPath {
    const cmd = b.addSystemCommand(&.{glslc orelse "glslc"});
    cmd.addArgs(&.{ "--target-env=vulkan1.1", "-O" });
    cmd.addFileArg(b.path(src));
    cmd.addArg("-o");
    const spv = cmd.addOutputFileArg(out);
    cmd.has_side_effects = false;
    if (glslc == null) cmd.step.dependOn(&b.addFail(missing_glslc_message).step);
    return spv;
}

const missing_glslc_message =
    \\'glslc' was not found, so the compute shaders cannot be compiled.
    \\
    \\It ships with the Vulkan SDK: https://vulkan.lunarg.com/sdk/home
    \\  winget install KhronosGroup.VulkanSDK
    \\
    \\The installer sets VULKAN_SDK, but only for shells started afterwards --
    \\if it was just installed, open a new terminal. Searched: -Dglslc=,
    \\$VULKAN_SDK, the versioned directories under <drive>\VulkanSDK, and PATH.
    \\
    \\To point at a compiler elsewhere: zig build -Dglslc=<path to glslc>
;

/// Locate `glslc`, or null when nothing on this machine has one.
///
/// Four places, in order of how specific they are. The scan of
/// `<drive>\VulkanSDK` is not redundant with `VULKAN_SDK`: the installer sets
/// that variable only for shells started afterwards, and puts nothing on
/// `PATH`, so the terminal that ran the install would otherwise be unable to
/// build.
fn findGlslc(b: *std.Build, override: ?[]const u8) ?[]const u8 {
    if (override) |p| return p;

    const exe = if (builtin.os.tag == .windows) "glslc.exe" else "glslc";

    if (b.graph.environ_map.get("VULKAN_SDK")) |sdk| {
        const bin = if (builtin.os.tag == .windows) "Bin" else "bin";
        const path = b.pathJoin(&.{ sdk, bin, exe });
        if (isFile(b, path)) return path;
    }

    if (builtin.os.tag == .windows) {
        const drive = b.graph.environ_map.get("SystemDrive") orelse "C:";
        if (newestSdkGlslc(b, b.fmt("{s}\\VulkanSDK", .{drive}), exe)) |path| return path;
    }

    if (b.graph.environ_map.get("PATH")) |path_var| {
        const sep = if (builtin.os.tag == .windows) ';' else ':';
        var it = std.mem.tokenizeScalar(u8, path_var, sep);
        while (it.next()) |dir| {
            const path = b.pathJoin(&.{ dir, exe });
            if (isFile(b, path)) return path;
        }
    }
    return null;
}

/// `glslc` from the highest-numbered SDK under `root`, or null.
fn newestSdkGlslc(b: *std.Build, root: []const u8, exe: []const u8) ?[]const u8 {
    const io = b.graph.io;
    var dir = std.Io.Dir.cwd().openDir(io, root, .{ .iterate = true }) catch return null;
    defer dir.close(io);

    var best: ?[]const u8 = null;
    var best_version: [4]u32 = @splat(0);

    var it = dir.iterate();
    while (it.next(io) catch null) |entry| {
        if (entry.kind != .directory) continue;
        const path = b.pathJoin(&.{ root, entry.name, "Bin", exe });
        if (!isFile(b, path)) continue;

        const version = parseVersion(entry.name);
        if (best != null and !newer(version, best_version)) continue;
        best = path;
        best_version = version;
    }
    return best;
}

/// `"1.4.357.0"` as four numbers. Missing or non-numeric components read zero,
/// which sorts them below any real version rather than rejecting the directory.
fn parseVersion(name: []const u8) [4]u32 {
    var out: [4]u32 = @splat(0);
    var it = std.mem.splitScalar(u8, name, '.');
    for (&out) |*component| {
        const part = it.next() orelse break;
        component.* = std.fmt.parseInt(u32, part, 10) catch 0;
    }
    return out;
}

fn newer(a: [4]u32, b: [4]u32) bool {
    for (a, b) |x, y| {
        if (x != y) return x > y;
    }
    return false;
}

fn isFile(b: *std.Build, path: []const u8) bool {
    const stat = std.Io.Dir.cwd().statFile(b.graph.io, path, .{}) catch return false;
    return stat.kind == .file;
}

/// Make the compiled SPIR-V reachable from `@embedFile`.
fn addShaders(module: *std.Build.Module, shaders: Shaders) void {
    module.addAnonymousImport("raymarch_spv", .{ .root_source_file = shaders.raymarch });
    module.addAnonymousImport("composite_spv", .{ .root_source_file = shaders.composite });
}

fn buildOptions(b: *std.Build, profile: bool) *std.Build.Module {
    const options = b.addOptions();
    options.addOption(bool, "profile", profile);
    return options.createModule();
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
