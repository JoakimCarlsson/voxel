const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    // A software raymarcher in Debug is roughly 20x slower than ReleaseFast,
    // which reads as "the engine is broken" rather than "this is a debug build",
    // so the default is fast.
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
    // are compiled out by default. `zig build bench` builds its own copy with
    // them enabled, so nobody has to remember this flag to get a diagnosis.
    const profile = b.option(
        bool,
        "profile",
        "Compile per-voxel profiling counters into the main executable",
    ) orelse false;

    // -- engine module (two flavours: instrumented and not) ------------------

    const engine = b.addModule("voxel", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    engine.addImport("build_options", buildOptions(b, profile));
    linkPlatform(target, engine);

    // Benchmarks are meaningless in Debug and useless without the fine
    // counters, so the bench build pins both rather than trusting flags.
    const engine_bench = b.createModule(.{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = .ReleaseFast,
    });
    engine_bench.addImport("build_options", buildOptions(b, true));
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

fn buildOptions(b: *std.Build, profile: bool) *std.Build.Module {
    const options = b.addOptions();
    options.addOption(bool, "profile", profile);
    return options.createModule();
}

/// The window is raw Win32: no GLFW, no SDL, no Vulkan SDK.
fn linkPlatform(target: std.Build.ResolvedTarget, module: *std.Build.Module) void {
    if (target.result.os.tag != .windows) return;
    module.linkSystemLibrary("user32", .{});
    module.linkSystemLibrary("gdi32", .{});
}
