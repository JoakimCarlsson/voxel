//! Build for the engine package.
//!
//! Exposes one module, `voxel`, and a `test` step that runs the engine's own
//! tests. Nothing here knows about a game: this package builds and tests on its
//! own, and any project can depend on it by path or by URL.
//!
//! Options:
//!
//!   -Doptimize=  ReleaseFast by default. Declared by hand, not through
//!                `standardOptimizeOption`.
//!   -Dprofile=   compile the fine-grained per-voxel counters in, on both the
//!                host and the device, where it sets the shader's `COUNTERS`
//!                specialization constant. Off by default.
//!   -Ddebug_draw= compile the immediate-mode debug geometry API in. On by
//!                default; off makes every `DebugDraw` call vanish.
//!   -Dglslc=     path to the shader compiler, when the search would not find it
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

    const debug_draw = b.option(
        bool,
        "debug_draw",
        "Compile the immediate-mode debug geometry API into the engine (default: true)",
    ) orelse true;

    const glslc = b.option(
        []const u8,
        "glslc",
        "Path to the glslc shader compiler, when it is somewhere the search would not look",
    );

    const engine = b.addModule("voxel", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    engine.addImport("build_options", buildOptions(b, profile, debug_draw));
    addShaders(engine, compileShaders(b, glslc));
    linkPlatform(target, engine);

    const engine_tests = b.addTest(.{ .root_module = engine });
    const test_step = b.step("test", "Run the engine test suite");
    test_step.dependOn(&b.addRunArtifact(engine_tests).step);

    const without_debug_draw = b.createModule(.{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    without_debug_draw.addImport("build_options", buildOptions(b, profile, false));
    addShaders(without_debug_draw, compileShaders(b, glslc));
    linkPlatform(target, without_debug_draw);
    test_step.dependOn(&b.addRunArtifact(b.addTest(.{ .root_module = without_debug_draw })).step);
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
        .raymarch = compileShader(b, glslc, "src/render/shaders/raymarch.comp", "raymarch.spv"),
        .composite = compileShader(b, glslc, "src/render/shaders/composite.comp", "composite.spv"),
    };
}

/// Compile one shader.
///
/// The target environment matches the instance version `Gpu.zig` asks for. A
/// null `glslc` means the search found nothing: the command is still created,
/// but ordered behind a failing step so the reader gets `missing_glslc_message`
/// rather than the operating system's `FileNotFound` on a command they never
/// typed.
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

fn buildOptions(b: *std.Build, profile: bool, debug_draw: bool) *std.Build.Module {
    const options = b.addOptions();
    options.addOption(bool, "profile", profile);
    options.addOption(bool, "debug_draw", debug_draw);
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
