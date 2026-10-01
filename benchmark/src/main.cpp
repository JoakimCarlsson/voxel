#include "arguments.hpp"
#include "benchmark_app.hpp"
#include "scenario.hpp"
#include "settings.hpp"

#include <cstdio>
#include <exception>
#include <string>
#include <voxel/engine.hpp>

namespace {

/** Reports whether a named flag is on the command line. */
bool has_argument(int argc, char** argv, std::string_view name) {
    for (int i = 1; i < argc; ++i) {
        if (name == argv[i]) {
            return true;
        }
    }
    return false;
}

/**
 * Returns the defaults, or the saved settings when the launcher will be shown.
 */
voxel::bench::BenchmarkSettings starting_settings(int argc, char** argv) {
    voxel::bench::BenchmarkSettings settings = voxel::bench::default_settings();
    const bool shows_launcher = !has_argument(argc, argv, "--headless") &&
                                !has_argument(argc, argv, "--run") &&
                                !has_argument(argc, argv, "--settings");
    if (shows_launcher) {
        std::string ignored;
        if (const auto saved = voxel::bench::load_settings(
                voxel::bench::user_settings_path(), ignored)) {
            settings = *saved;
        }
    }
    return settings;
}

/**
 * Returns the display the window is created with; fullscreen starts at
 * 1280x720.
 */
voxel::bench::DisplayConfig
created_window(const voxel::bench::BenchmarkSettings& settings) {
    const std::vector<voxel::bench::DisplayConfig> configs =
        voxel::bench::display_configs(settings);
    voxel::bench::DisplayConfig created{voxel::DisplayMode::Windowed, 1600,
                                        900};
    if (!configs.empty()) {
        created.width = configs.front().width;
        created.height = configs.front().height;
        if (configs.front().mode == voxel::DisplayMode::Fullscreen) {
            created.width = 1280;
            created.height = 720;
        }
    }
    return created;
}

/**
 * Builds the engine run options from the command line and the created window.
 */
voxel::RunOptions run_options_for(int argc, char** argv,
                                  const voxel::bench::CommandLine& line,
                                  const voxel::bench::DisplayConfig& created) {
    voxel::RunOptions options = voxel::parse_run_options(argc, argv);
    options.window.title = "Voxel Benchmark";
    options.window.width = static_cast<int>(created.width);
    options.window.height = static_cast<int>(created.height);
    options.headless = line.headless;
    options.vsync = line.vsync;
    options.fixed_frame_time = true;
    options.profile = line.settings.output / "benchmark.vprof";
    return options;
}

} // namespace

/**
 * Runs the benchmark; returns 0 on success and 2 for invalid arguments or
 * settings.
 */
int main(int argc, char** argv) {
    const voxel::bench::CommandLine line = voxel::bench::parse_command_line(
        argc, argv, starting_settings(argc, argv));
    if (line.help) {
        voxel::bench::print_usage();
        return 0;
    }
    if (line.list) {
        voxel::bench::print_scenarios();
        return 0;
    }
    if (!line.error.empty()) {
        std::fprintf(stderr, "%s\n", line.error.c_str());
        return 2;
    }
    if (line.print_settings) {
        std::fputs(voxel::bench::settings_json(line.settings).c_str(), stdout);
        return 0;
    }
    if (line.save_settings &&
        !voxel::bench::save_settings(*line.save_settings, line.settings)) {
        std::fprintf(stderr, "cannot write %s\n",
                     line.save_settings->string().c_str());
        return 2;
    }
    if (line.headless && voxel::bench::effective_mode(line.settings) ==
                             voxel::bench::RunMode::DisplaySweep) {
        std::fprintf(stderr, "comparing several displays needs a window, so "
                             "it cannot run with --headless\n");
        return 2;
    }
    const bool launcher = !line.headless && !line.run_now;
    if (line.settings.scenarios.empty() && !launcher) {
        std::fprintf(stderr, "no scenarios selected\n");
        return 2;
    }
    std::filesystem::create_directories(line.settings.output);
    const voxel::bench::DisplayConfig created = created_window(line.settings);
    const voxel::RunOptions run_options =
        run_options_for(argc, argv, line, created);
    voxel::bench::BenchmarkApp app{{line.settings, !line.headless, launcher,
                                    line.headless, run_options.profile,
                                    created}};
    return voxel::run(app, run_options);
}
