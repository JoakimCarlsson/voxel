#include "arguments.hpp"

#include "scenario.hpp"
#include "scoring.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <span>

namespace voxel::bench {

namespace {

/** The command line arguments as a span. */
using Arguments = std::span<char*>;

/** Returns the argument following a named option, or null when absent. */
const char* option_value(Arguments arguments, std::string_view name) {
    for (std::size_t i = 1; i + 1 < arguments.size(); ++i) {
        if (name == arguments[i]) {
            return arguments[i + 1];
        }
    }
    return nullptr;
}

/** Reports whether a named flag is present. */
bool has_flag(Arguments arguments, std::string_view name) {
    for (std::size_t i = 1; i < arguments.size(); ++i) {
        if (name == arguments[i]) {
            return true;
        }
    }
    return false;
}

/** Splits text on a separator character. */
std::vector<std::string> split(std::string_view text, char separator) {
    std::vector<std::string> parts;
    while (!text.empty()) {
        const std::size_t cut = text.find(separator);
        parts.emplace_back(text.substr(0, cut));
        text = cut == std::string_view::npos ? std::string_view{}
                                             : text.substr(cut + 1);
    }
    return parts;
}

/** Maps a window mode name to its mode. */
std::optional<DisplayMode> mode_named(const std::string& name) {
    if (name == "windowed") {
        return DisplayMode::Windowed;
    }
    if (name == "borderless") {
        return DisplayMode::Borderless;
    }
    if (name == "fullscreen") {
        return DisplayMode::Fullscreen;
    }
    return std::nullopt;
}

/** Applies the numeric options to the settings; always returns true. */
bool apply_numbers(Arguments arguments, BenchmarkSettings& s) {
    const auto number = [&](std::string_view name, double& value) {
        if (const char* text = option_value(arguments, name)) {
            value = std::strtod(text, nullptr);
        }
    };
    const auto whole = [&](std::string_view name, std::uint32_t& value) {
        if (const char* text = option_value(arguments, name)) {
            value = static_cast<std::uint32_t>(std::strtoul(text, nullptr, 10));
        }
    };
    number("--budget-ms", s.budget_ms);
    whole("--stage-frames", s.stage_frames);
    whole("--max-stages", s.max_stages);
    whole("--threads", s.threads);
    whole("--lanes", s.lanes);
    whole("--repeat", s.repeats);
    s.repeats = std::max(1U, s.repeats);
    return true;
}

/**
 * Applies the scenario, window mode and resolution options.
 * @return An error message, or an empty string on success.
 */
std::string apply_lists(Arguments arguments, BenchmarkSettings& s) {
    if (const char* text = option_value(arguments, "--scenario")) {
        const std::string_view value = text;
        if (value == "all") {
            s.scenarios = all_scenarios();
        } else if (value == "physics" || value == "rendering") {
            s.scenarios.clear();
            for (const std::string& name : all_scenarios()) {
                if (is_rendering_scenario(name) == (value == "rendering")) {
                    s.scenarios.push_back(name);
                }
            }
        } else {
            s.scenarios = split(value, ',');
        }
    }
    deduplicate(s.scenarios);
    const std::vector<std::string> known = all_scenarios();
    for (const std::string& name : s.scenarios) {
        if (std::ranges::find(known, name) == known.end()) {
            return "unknown scenario '" + name + "'";
        }
    }
    if (const char* text = option_value(arguments, "--display")) {
        s.window_modes.clear();
        for (const std::string& name : split(text, ',')) {
            const auto mode = mode_named(name);
            if (!mode) {
                return "unknown window mode '" + name + "'";
            }
            s.window_modes.push_back(*mode);
        }
    }
    if (const char* text = option_value(arguments, "--resolution")) {
        s.resolutions.clear();
        for (const std::string& item : split(text, ',')) {
            const std::size_t x = item.find('x');
            if (x == std::string::npos) {
                return "resolutions look like 1920x1080";
            }
            s.resolutions.push_back(
                {static_cast<int>(
                     std::strtol(item.substr(0, x).c_str(), nullptr, 10)),
                 static_cast<int>(
                     std::strtol(item.substr(x + 1).c_str(), nullptr, 10))});
        }
    }
    const char* width = option_value(arguments, "--width");
    const char* height = option_value(arguments, "--height");
    if (width != nullptr || height != nullptr) {
        const DisplaySize first = s.resolutions.empty() ? DisplaySize{1600, 900}
                                                        : s.resolutions.front();
        s.resolutions = {
            {width != nullptr
                 ? static_cast<int>(std::strtol(width, nullptr, 10))
                 : first.width,
             height != nullptr
                 ? static_cast<int>(std::strtol(height, nullptr, 10))
                 : first.height}};
    }
    return {};
}

} // namespace

CommandLine parse_command_line(int argc, char** argv,
                               const BenchmarkSettings& base) {
    const Arguments arguments{argv, static_cast<std::size_t>(argc)};
    CommandLine line;
    line.settings = base;
    line.help = has_flag(arguments, "--help");
    line.list = has_flag(arguments, "--list");
    line.print_settings = has_flag(arguments, "--print-settings");
    line.headless = has_flag(arguments, "--headless");
    line.vsync = has_flag(arguments, "--vsync");
    line.run_now = has_flag(arguments, "--run");
    if (const char* file = option_value(arguments, "--settings")) {
        line.settings_given = true;
        std::string failure;
        const auto loaded = load_settings(file, failure);
        if (!loaded) {
            line.error = failure;
            return line;
        }
        line.settings = *loaded;
    }
    if (const char* file = option_value(arguments, "--save-settings")) {
        line.save_settings = file;
    }
    BenchmarkSettings& s = line.settings;
    if (const char* text = option_value(arguments, "--mode")) {
        const std::string name = text;
        if (name == "score") {
            s.mode = RunMode::Score;
        } else if (name == "threads") {
            s.mode = RunMode::ThreadSweep;
        } else {
            line.error = "unknown mode '" + name + "'";
            return line;
        }
    }
    if (has_flag(arguments, "--threads-sweep")) {
        s.mode = RunMode::ThreadSweep;
    }
    apply_numbers(arguments, s);
    if (has_flag(arguments, "--no-sleep")) {
        s.sleeping = false;
    }
    if (has_flag(arguments, "--no-continuous")) {
        s.continuous = false;
    }
    if (const char* text = option_value(arguments, "--baseline")) {
        s.baseline = text;
    }
    if (const char* text = option_value(arguments, "--out")) {
        s.output = text;
    }
    line.error = apply_lists(arguments, s);
    if (line.error.empty() && s.mode == RunMode::ThreadSweep &&
        !option_value(arguments, "--scenario") && !line.settings_given) {
        s.scenarios.erase(std::remove_if(s.scenarios.begin(), s.scenarios.end(),
                                         [](const std::string& name) {
                                             return is_rendering_scenario(name);
                                         }),
                          s.scenarios.end());
    }
    return line;
}

void print_usage() {
    std::printf(
        "voxel_benchmark [options]\n"
        "  With a window and no --run it opens the launcher; --headless or\n"
        "  --run starts straight away. Every setting is also a flag.\n\n"
        "  --settings FILE            load settings (see --print-settings)\n"
        "  --save-settings FILE       write the effective settings\n"
        "  --print-settings           print the effective settings and exit\n"
        "  --list                     list the scenarios\n"
        "  --scenario NAMES           name[,name...], all, physics or "
        "rendering\n"
        "  --mode score|threads\n"
        "  --threads N   --lanes 4|8  --repeat N  --budget-ms MS\n"
        "  --stage-frames N  --max-stages N  --no-sleep  --no-continuous\n"
        "  --display MODE[,MODE...]   windowed, borderless, fullscreen\n"
        "  --resolution WxH[,WxH...]  --width N  --height N\n"
        "                             several modes or resolutions run the\n"
        "                             same scenarios on each and compare them\n"
        "  --threads-sweep            shorthand for --mode threads\n"
        "  --baseline DIR  --out DIR  --headless  --vsync  --run\n");
}

void print_scenarios() {
    for (const std::string_view name : scenario_names()) {
        const std::unique_ptr<Scenario> scenario = make_scenario(name);
        std::printf("%-12s %-9s %s\n", std::string{name}.c_str(),
                    is_rendering_scenario(name) ? "rendering" : "physics",
                    std::string{scenario->unit()}.c_str());
    }
}

} // namespace voxel::bench
