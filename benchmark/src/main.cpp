#include "benchmark_app.hpp"
#include "report.hpp"
#include "scenario.hpp"
#include "scoring.hpp"
#include "sweep.hpp"

#include <cstdio>
#include <cstdlib>
#include <exception>
#include <span>
#include <string>
#include <voxel/engine.hpp>
#include <voxel/profile_capture.hpp>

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
        "voxel_benchmark [--scenario NAME[,NAME...]|all]\n"
        "                [--headless] [--vsync] [--width N] [--height N]\n"
        "                [--budget-ms MS] [--stage-frames N] [--max-stages N]\n"
        "                [--threads N|--threads-sweep] [--lanes 4|8] "
        "[--no-sleep] "
        "[--no-continuous]\n"
        "                [--out DIR] [--list]\n");
}

std::vector<std::string> requested_scenarios(Arguments arguments) {
    const char* text = option_value(arguments, "--scenario");
    std::vector<std::string> names;
    if (text == nullptr || std::string_view{text} == "all") {
        const bool physics_only = has_flag(arguments, "--threads-sweep");
        for (const std::string_view name : voxel::bench::scenario_names()) {
            if (!physics_only || !voxel::bench::is_rendering_scenario(name)) {
                names.emplace_back(name);
            }
        }
        return names;
    }
    std::string_view rest = text;
    while (!rest.empty()) {
        const std::size_t comma = rest.find(',');
        names.emplace_back(rest.substr(0, comma));
        rest = comma == std::string_view::npos ? std::string_view{}
                                               : rest.substr(comma + 1);
    }
    return names;
}

voxel::bench::BenchmarkOptions benchmark_options(Arguments arguments) {
    voxel::bench::BenchmarkOptions options{};
    options.budget_ms =
        number_option(arguments, "--budget-ms", options.budget_ms);
    options.stage_frames = static_cast<std::uint32_t>(
        number_option(arguments, "--stage-frames", options.stage_frames));
    options.max_stages = static_cast<std::uint32_t>(
        number_option(arguments, "--max-stages", options.max_stages));
    options.threads = static_cast<std::uint32_t>(
        number_option(arguments, "--threads", options.threads));
    options.lanes = static_cast<std::uint32_t>(
        number_option(arguments, "--lanes", options.lanes));
    options.sleeping = !has_flag(arguments, "--no-sleep");
    options.continuous = !has_flag(arguments, "--no-continuous");
    return options;
}

int run_suite(Arguments arguments) {
    const std::vector<std::string> names = requested_scenarios(arguments);
    for (const std::string& name : names) {
        if (!voxel::bench::make_scenario(name)) {
            std::fprintf(stderr, "unknown scenario '%s'\n", name.c_str());
            return 2;
        }
    }
    const voxel::bench::BenchmarkOptions options = benchmark_options(arguments);
    const bool sweep = has_flag(arguments, "--threads-sweep");
    std::vector<voxel::bench::RunSpec> runs;
    for (const std::string& name : names) {
        if (sweep) {
            for (const std::uint32_t threads :
                 voxel::bench::sweep_thread_counts) {
                runs.push_back({name, threads});
            }
        } else {
            runs.push_back({name, options.threads});
        }
    }
    const char* out = option_value(arguments, "--out");
    const std::filesystem::path output =
        out != nullptr ? out : "benchmark-results";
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
    run_options.profile = output / "benchmark.vprof";

    voxel::bench::BenchmarkApp app{runs, options, !run_options.headless, sweep};
    const int code = voxel::run(app, run_options);
    if (code != 0) {
        return code;
    }

    voxel::bench::ReportContext context{};
    context.options = options;
    context.width = static_cast<std::uint32_t>(run_options.window.width);
    context.height = static_cast<std::uint32_t>(run_options.window.height);
    context.headless = run_options.headless;
    context.vsync = run_options.vsync;
    context.output = output;
    voxel::ProfileCapture capture;
    try {
        capture = voxel::load_profile_capture(run_options.profile);
    } catch (const std::exception& problem) {
        std::fprintf(stderr, "cannot read %s: %s\n",
                     run_options.profile.string().c_str(), problem.what());
    }
    std::vector<voxel::bench::ScoreEntry> entries;
    for (const voxel::bench::ScenarioResult& result : app.results()) {
        voxel::bench::ReportContext run_context = context;
        run_context.options.threads = result.threads;
        if (sweep) {
            run_context.file_suffix = "-t" + std::to_string(result.threads);
        }
        voxel::bench::write_report(run_context, capture, result);
        entries.push_back({result.name, result.units, result.points});
    }
    if (sweep) {
        const std::vector<voxel::bench::SweepRow> rows =
            voxel::bench::sweep_rows(app.results());
        voxel::bench::print_sweep_table(rows);
        voxel::bench::write_sweep_json(output, rows);
        return 0;
    }
    if (!entries.empty()) {
        voxel::bench::print_score_summary(entries);
        voxel::bench::write_score_summary(output, entries);
    }
    return 0;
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
    return run_suite(arguments);
}
