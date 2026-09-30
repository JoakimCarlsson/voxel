#include "benchmark_app.hpp"
#include "report.hpp"
#include "scenario.hpp"

#include <charconv>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <span>
#include <string>
#include <thread>
#include <voxel/desktop.hpp>
#include <voxel/engine.hpp>
#include <voxel/process.hpp>

namespace {

using Arguments = std::span<char*>;

const char* option_value(Arguments arguments, std::string_view name) {
    for (std::size_t i = 1; i + 1 < arguments.size(); ++i) {
        if (name == arguments[i]) {
            return arguments[i + 1];
        }
    }
    return nullptr;
}

bool has_flag(Arguments arguments, std::string_view name) {
    for (std::size_t i = 1; i < arguments.size(); ++i) {
        if (name == arguments[i]) {
            return true;
        }
    }
    return false;
}

double number_option(Arguments arguments, std::string_view name,
                     double fallback) {
    const char* text = option_value(arguments, name);
    return text != nullptr ? std::strtod(text, nullptr) : fallback;
}

void print_usage() {
    std::printf(
        "voxel_benchmark [--scenario "
        "pile|rain|barrage|demolition|city|lights|smoke|terrain|all]\n"
        "                [--headless] [--vsync] [--width N] [--height N]\n"
        "                [--budget-ms MS] [--stage-frames N] [--max-stages N]\n"
        "                [--out DIR] [--list]\n");
}

int run_scenario(Arguments arguments, std::string_view name) {
    auto scenario = voxel::bench::make_scenario(name);
    if (!scenario) {
        std::fprintf(stderr, "unknown scenario '%s'\n",
                     std::string{name}.c_str());
        return 2;
    }
    voxel::bench::BenchmarkOptions options{};
    options.budget_ms =
        number_option(arguments, "--budget-ms", options.budget_ms);
    options.stage_frames = static_cast<std::uint32_t>(
        number_option(arguments, "--stage-frames", options.stage_frames));
    options.max_stages = static_cast<std::uint32_t>(
        number_option(arguments, "--max-stages", options.max_stages));
    const std::filesystem::path output =
        option_value(arguments, "--out") != nullptr
            ? option_value(arguments, "--out")
            : "benchmark-results";
    std::filesystem::create_directories(output);

    voxel::RunOptions run_options = voxel::parse_run_options(
        static_cast<int>(arguments.size()), arguments.data());
    run_options.window.title = "Voxel Benchmark";
    if (option_value(arguments, "--width") == nullptr) {
        run_options.window.width = 1600;
        run_options.window.height = 900;
    }
    run_options.vsync = has_flag(arguments, "--vsync");
    run_options.fixed_frame_time = true;
    run_options.profile = output / (std::string{scenario->name()} + ".vprof");

    voxel::bench::BenchmarkApp app{*scenario, options};
    const int code = voxel::run(app, run_options);
    if (code != 0) {
        return code;
    }
    voxel::bench::ReportContext context{};
    context.scenario = scenario->name();
    context.unit = scenario->unit();
    context.options = options;
    context.width = static_cast<std::uint32_t>(run_options.window.width);
    context.height = static_cast<std::uint32_t>(run_options.window.height);
    context.headless = run_options.headless;
    context.vsync = run_options.vsync;
    context.capture = run_options.profile;
    context.output = output;
    voxel::bench::write_report(context, app.stages(), app.score());
    return 0;
}

int run_every_scenario(Arguments arguments) {
    int worst = 0;
    for (const std::string_view name : voxel::bench::scenario_names()) {
        voxel::ProcessConfig config{};
        config.executable = voxel::executable_path();
        for (std::size_t i = 1; i < arguments.size(); ++i) {
            if (std::string_view{arguments[i]} == "--scenario") {
                ++i;
                continue;
            }
            config.arguments.emplace_back(arguments[i]);
        }
        config.arguments.emplace_back("--scenario");
        config.arguments.emplace_back(name);
        voxel::Process process{config};
        if (!process.started()) {
            std::fprintf(stderr, "cannot start: %s\n", process.error().c_str());
            return 1;
        }
        while (!process.exit_code().has_value()) {
            std::fputs(process.take_output().c_str(), stdout);
            std::fflush(stdout);
            std::this_thread::sleep_for(std::chrono::milliseconds{50});
        }
        process.drain();
        std::fputs(process.take_output().c_str(), stdout);
        worst = std::max(worst, process.exit_code().value_or(1));
    }
    return worst;
}

} // namespace

int main(int argc, char** argv) {
    const Arguments arguments{argv, static_cast<std::size_t>(argc)};
    if (has_flag(arguments, "--help")) {
        print_usage();
        return 0;
    }
    if (has_flag(arguments, "--list")) {
        for (const std::string_view name : voxel::bench::scenario_names()) {
            std::printf("%s\n", std::string{name}.c_str());
        }
        return 0;
    }
    const char* scenario = option_value(arguments, "--scenario");
    if (scenario == nullptr || std::string_view{scenario} == "all") {
        return run_every_scenario(arguments);
    }
    return run_scenario(arguments, scenario);
}
