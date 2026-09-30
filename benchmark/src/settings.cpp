#include "settings.hpp"

#include "json_reader.hpp"
#include "scenario.hpp"

#include <algorithm>
#include <cstdio>
#include <fstream>
#include <sstream>

namespace voxel::bench {

namespace {

std::optional<DisplayMode> mode_from_name(const std::string& name) {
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

std::optional<RunMode> run_mode_from_name(const std::string& name) {
    if (name == "score") {
        return RunMode::Score;
    }
    if (name == "threads") {
        return RunMode::ThreadSweep;
    }
    if (name == "display") {
        return RunMode::DisplaySweep;
    }
    return std::nullopt;
}

std::vector<DisplayConfig> sweep_configs(const BenchmarkSettings& settings) {
    std::vector<DisplayConfig> configs;
    for (const DisplayMode mode : settings.sweep_modes) {
        for (const DisplaySize size : settings.sweep_resolutions) {
            configs.push_back({mode, static_cast<std::uint32_t>(size.width),
                               static_cast<std::uint32_t>(size.height)});
        }
    }
    return configs;
}

std::string quoted(const std::string& text) {
    std::string result = "\"";
    for (const char c : text) {
        if (c == '"' || c == '\\') {
            result += '\\';
        }
        result += c;
    }
    return result + "\"";
}

} // namespace

BenchmarkSettings default_settings() {
    BenchmarkSettings settings;
    settings.scenarios = all_scenarios();
    return settings;
}

std::vector<std::string> all_scenarios() {
    std::vector<std::string> names;
    for (const std::string_view name : scenario_names()) {
        names.emplace_back(name);
    }
    return names;
}

std::string display_mode_name(DisplayMode mode) {
    switch (mode) {
    case DisplayMode::Borderless:
        return "borderless";
    case DisplayMode::Fullscreen:
        return "fullscreen";
    default:
        return "windowed";
    }
}

std::string display_label(const DisplayConfig& display) {
    return display_mode_name(display.mode) + " " +
           std::to_string(display.width) + "x" + std::to_string(display.height);
}

std::string run_mode_name(RunMode mode) {
    switch (mode) {
    case RunMode::ThreadSweep:
        return "threads";
    case RunMode::DisplaySweep:
        return "display";
    default:
        return "score";
    }
}

std::vector<RunSpec> make_runs(const BenchmarkSettings& settings) {
    std::vector<RunSpec> runs;
    switch (settings.mode) {
    case RunMode::Score:
        for (std::uint32_t repeat = 0; repeat < settings.repeats; ++repeat) {
            for (const std::string& name : settings.scenarios) {
                runs.push_back(
                    {name, settings.threads, repeat, settings.display});
            }
        }
        break;
    case RunMode::ThreadSweep:
        for (const std::string& name : settings.scenarios) {
            for (const std::uint32_t threads : sweep_thread_counts) {
                runs.push_back({name, threads, 0, settings.display});
            }
        }
        break;
    case RunMode::DisplaySweep:
        for (const DisplayConfig& display : sweep_configs(settings)) {
            for (const std::string& name : settings.scenarios) {
                runs.push_back({name, settings.threads, 0, display});
            }
        }
        break;
    }
    return runs;
}

BenchmarkOptions make_options(const BenchmarkSettings& settings) {
    BenchmarkOptions options;
    options.budget_ms = settings.budget_ms;
    options.stage_frames = settings.stage_frames;
    options.max_stages = settings.max_stages;
    options.threads = settings.threads;
    options.lanes = settings.lanes;
    options.sleeping = settings.sleeping;
    options.continuous = settings.continuous;
    options.repeats = settings.mode == RunMode::Score ? settings.repeats : 1;
    options.baseline = settings.baseline;
    return options;
}

std::string settings_json(const BenchmarkSettings& s) {
    std::ostringstream text;
    text << "{\n  \"format\": \"voxel.benchmark.settings\",\n  \"version\": "
         << settings_version << ",\n  \"scenarios\": [";
    for (std::size_t i = 0; i < s.scenarios.size(); ++i) {
        text << (i == 0 ? "" : ", ") << quoted(s.scenarios[i]);
    }
    char numbers[320];
    std::snprintf(numbers, sizeof numbers,
                  "],\n  \"mode\": \"%s\",\n  \"threads\": %u,\n  \"lanes\": "
                  "%u,\n  \"budget_ms\": %.4f,\n  \"stage_frames\": %u,\n  "
                  "\"max_stages\": %u,\n  \"repeats\": %u,\n  \"sleeping\": "
                  "%s,\n  \"continuous\": %s,\n",
                  run_mode_name(s.mode).c_str(), s.threads, s.lanes,
                  s.budget_ms, s.stage_frames, s.max_stages, s.repeats,
                  s.sleeping ? "true" : "false",
                  s.continuous ? "true" : "false");
    text << numbers;
    text << "  \"display\": {\"mode\": "
         << quoted(display_mode_name(s.display.mode))
         << ", \"width\": " << s.display.width
         << ", \"height\": " << s.display.height << "},\n";
    text << "  \"display_sweep\": {\"modes\": [";
    for (std::size_t i = 0; i < s.sweep_modes.size(); ++i) {
        text << (i == 0 ? "" : ", ")
             << quoted(display_mode_name(s.sweep_modes[i]));
    }
    text << "], \"resolutions\": [";
    for (std::size_t i = 0; i < s.sweep_resolutions.size(); ++i) {
        text << (i == 0 ? "" : ", ") << "[" << s.sweep_resolutions[i].width
             << ", " << s.sweep_resolutions[i].height << "]";
    }
    text << "]},\n  \"baseline\": " << quoted(s.baseline.string())
         << ",\n  \"output\": " << quoted(s.output.string()) << "\n}\n";
    return text.str();
}

std::optional<BenchmarkSettings> parse_settings(const std::string& text,
                                                std::string& error) {
    const auto parsed = parse_json(text);
    if (!parsed || parsed->kind != JsonValue::Kind::Object) {
        error = "the settings are not a JSON object";
        return std::nullopt;
    }
    const auto version =
        static_cast<std::uint32_t>(parsed->number_or("version", 0));
    if (version != settings_version) {
        error = "settings version " + std::to_string(version) +
                " found, version " + std::to_string(settings_version) +
                " required";
        return std::nullopt;
    }
    BenchmarkSettings s = default_settings();
    if (const JsonValue* names = parsed->find("scenarios")) {
        s.scenarios.clear();
        const std::vector<std::string> known = all_scenarios();
        for (const JsonValue& item : names->array) {
            if (std::ranges::find(known, item.string) == known.end()) {
                error = "unknown scenario '" + item.string + "'";
                return std::nullopt;
            }
            s.scenarios.push_back(item.string);
        }
    }
    const std::string mode = parsed->string_or("mode", "score");
    const auto run_mode = run_mode_from_name(mode);
    if (!run_mode) {
        error = "unknown mode '" + mode + "'";
        return std::nullopt;
    }
    s.mode = *run_mode;
    s.threads =
        static_cast<std::uint32_t>(parsed->number_or("threads", s.threads));
    s.lanes = static_cast<std::uint32_t>(parsed->number_or("lanes", s.lanes));
    s.budget_ms = parsed->number_or("budget_ms", s.budget_ms);
    s.stage_frames = static_cast<std::uint32_t>(
        parsed->number_or("stage_frames", s.stage_frames));
    s.max_stages = static_cast<std::uint32_t>(
        parsed->number_or("max_stages", s.max_stages));
    s.repeats = std::max(1U, static_cast<std::uint32_t>(
                                 parsed->number_or("repeats", s.repeats)));
    if (const JsonValue* value = parsed->find("sleeping")) {
        s.sleeping = value->boolean;
    }
    if (const JsonValue* value = parsed->find("continuous")) {
        s.continuous = value->boolean;
    }
    if (const JsonValue* display = parsed->find("display")) {
        const auto display_mode =
            mode_from_name(display->string_or("mode", "windowed"));
        if (!display_mode) {
            error = "unknown display mode";
            return std::nullopt;
        }
        s.display.mode = *display_mode;
        s.display.width = static_cast<std::uint32_t>(
            display->number_or("width", s.display.width));
        s.display.height = static_cast<std::uint32_t>(
            display->number_or("height", s.display.height));
    }
    if (const JsonValue* sweep = parsed->find("display_sweep")) {
        if (const JsonValue* modes = sweep->find("modes")) {
            s.sweep_modes.clear();
            for (const JsonValue& item : modes->array) {
                const auto sweep_mode = mode_from_name(item.string);
                if (!sweep_mode) {
                    error = "unknown display mode '" + item.string + "'";
                    return std::nullopt;
                }
                s.sweep_modes.push_back(*sweep_mode);
            }
        }
        if (const JsonValue* sizes = sweep->find("resolutions")) {
            s.sweep_resolutions.clear();
            for (const JsonValue& item : sizes->array) {
                if (item.array.size() == 2) {
                    s.sweep_resolutions.push_back(
                        {static_cast<int>(item.array[0].number),
                         static_cast<int>(item.array[1].number)});
                }
            }
        }
    }
    s.baseline = parsed->string_or("baseline", "");
    s.output = parsed->string_or("output", s.output.string());
    return s;
}

std::optional<BenchmarkSettings>
load_settings(const std::filesystem::path& path, std::string& error) {
    std::ifstream file{path};
    if (!file) {
        error = "cannot read " + path.string();
        return std::nullopt;
    }
    std::ostringstream text;
    text << file.rdbuf();
    return parse_settings(text.str(), error);
}

bool save_settings(const std::filesystem::path& path,
                   const BenchmarkSettings& settings) {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream file{path};
    if (!file) {
        return false;
    }
    file << settings_json(settings);
    return true;
}

std::filesystem::path user_settings_path() {
    return preference_directory("voxel", "benchmark") / "settings.json";
}

} // namespace voxel::bench
