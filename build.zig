const std = @import("std");
const builtin = @import("builtin");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    // The simulation in Debug is slow enough to read as "the engine is broken"
    // rather than "this is a debug build", so the default is fast. The renderer
    // no longer cares -- it is on the device either way.
    //
    // Declared by hand rather than with `standardOptimizeOption`: passing that
    // a `preferred_optimize_mode` makes it swap `-Doptimize=` for `-Drelease`,
    // which silently breaks the flag everyone already types.
    const optimize = b.option(
        std.builtin.OptimizeMode,
        "optimize",
        "Prioritize performance, safety, or binary size (default: ReleaseFast)",
    ) orelse .ReleaseFast;

    // Fine-grained per-voxel counters (`dda_steps`, `chunk_lookups`) live inside
    // the hottest loops, where even a branch on a global is measurable, so they
    // are compiled out by default. On the device side the same flag switches the
    // shader's `COUNTERS` specialization constant, so the atomics vanish too.
    // `zig build bench` builds its own copy with them enabled, so nobody has to
    // remember this flag to get a diagnosis.
    const profile = b.option(
        bool,
        "profile",
        "Compile per-voxel profiling counters into the main executable",
    ) orelse false;

    // -- engine module (two flavours: instrumented and not) ------------------

    // `glslc` comes from the Vulkan SDK and is normally found on its own; this
    // is for a compiler somewhere the search would not look.
    const glslc = b.option([]const u8, "glslc", "Path to the glslc shader compiler");

    // Shaders are compiled once and shared by both flavours of the engine.
    const shaders = compileShaders(b, glslc);

    const engine = b.addModule("voxel", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    engine.addImport("build_options", buildOptions(b, profile));
    addShaders(engine, shaders);
    linkPlatform(target, engine);

    // Benchmarks are meaningless in Debug and useless without the fine
    // counters, so the bench build pins both rather than trusting flags.
    const engine_bench = b.createModule(.{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = .ReleaseFast,
    });
    engine_bench.addImport("build_options", buildOptions(b, true));
    addShaders(engine_bench, shaders);
    linkPlatform(target, engine_bench);

    // -- the demo ------------------------------------------------------------

    const exe = b.addExecutable(.{
        .name = "voxel-destruction",
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{.{ .name = "voxel", .module = engine }},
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
            .root_source_file = b.path("src/bench.zig"),
            .target = target,
            .optimize = .ReleaseFast,
            .imports = &.{.{ .name = "voxel", .module = engine_bench }},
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

    const engine_tests = b.addTest(.{ .root_module = engine });
    const test_step = b.step("test", "Run tests");
    test_step.dependOn(&b.addRunArtifact(engine_tests).step);

    // Tests again with the fine counters compiled in, so the instrumented
    // build cannot rot: it is easy to add a counter that only breaks there.
    const profiled_tests = b.addTest(.{ .root_module = engine_bench });
    const test_profiled_step = b.step("test-profiled", "Run tests with profiling counters enabled");
    test_profiled_step.dependOn(&b.addRunArtifact(profiled_tests).step);
    test_step.dependOn(test_profiled_step);
}

const Shaders = struct {
    raymarch: std.Build.LazyPath,
    composite: std.Build.LazyPath,
};

/// Compile the compute shaders to SPIR-V with `glslc`, the one external tool
/// this project needs. See `docs/decisions.md` for why it is a dependency.
///
/// `override` is `-Dglslc=`, for a compiler somewhere none of the searches
/// would look.
fn compileShaders(b: *std.Build, override: ?[]const u8) Shaders {
    const glslc = findGlslc(b, override);
    return .{
        .raymarch = compileShader(b, glslc, "src/render/shaders/raymarch.comp", "raymarch.spv"),
        .composite = compileShader(b, glslc, "src/render/shaders/composite.comp", "composite.spv"),
    };
}

fn compileShader(
    b: *std.Build,
    glslc: ?[]const u8,
    src: []const u8,
    out: []const u8,
) std.Build.LazyPath {
    const cmd = b.addSystemCommand(&.{glslc orelse "glslc"});
    // Optimise for performance and target Vulkan 1.1, matching the instance
    // version requested in Gpu.zig.
    cmd.addArgs(&.{ "--target-env=vulkan1.1", "-O" });
    cmd.addFileArg(b.path(src));
    cmd.addArg("-o");
    const spv = cmd.addOutputFileArg(out);
    // The shader is not a Zig source file, so nothing else makes the build
    // notice an edit to it.
    cmd.has_side_effects = false;

    // Fail with instructions rather than with the operating system's
    // "FileNotFound" on a command the reader never typed. Ordering it before
    // the compile means the message is what surfaces, not the failed spawn.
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
/// Four places, in order of how specific they are. The PATH search is done
/// here rather than left to the process spawn so that a missing compiler is a
/// message about the Vulkan SDK instead of a `FileNotFound` on a command the
/// reader never typed.
fn findGlslc(b: *std.Build, override: ?[]const u8) ?[]const u8 {
    if (override) |p| return p;

    const exe = if (builtin.os.tag == .windows) "glslc.exe" else "glslc";

    if (b.graph.environ_map.get("VULKAN_SDK")) |sdk| {
        const bin = if (builtin.os.tag == .windows) "Bin" else "bin";
        const path = b.pathJoin(&.{ sdk, bin, exe });
        if (isFile(b, path)) return path;
    }

    // A Windows SDK install that predates the current shell leaves no
    // environment variable behind, but it does leave `<drive>\VulkanSDK\<version>`.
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
