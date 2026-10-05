#include "ops/ops.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <exception>
#include <fstream>
#include <map>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel::cli {
namespace {

constexpr double display_scale = 1000.0;
constexpr double percent = 100.0;

/** @brief Rounds a duration to three decimals. */
[[nodiscard]] double rounded(double value) {
    return std::round(value * display_scale) / display_scale;
}

/**
 * @brief Resolves a path against the working directory.
 * @param context The command context.
 * @param text An absolute or working-directory-relative path.
 */
[[nodiscard]] std::filesystem::path resolve(const Context& context,
                                            std::string_view text) {
    const std::filesystem::path path{std::string{text}};
    return path.is_absolute()
               ? path.lexically_normal()
               : (context.working_directory() / path).lexically_normal();
}

/** @brief Returns the name of a profile track. */
[[nodiscard]] std::string_view track_name(ProfileTrack track) {
    switch (track) {
    case ProfileTrack::Cpu:
        return "cpu";
    case ProfileTrack::Gpu:
        return "gpu";
    case ProfileTrack::Worker:
        break;
    }
    return "worker";
}

/**
 * @brief Loads a capture and summarizes it, skipping the leading frames given
 * by --skip.
 * @param context The command context.
 * @param text The capture path.
 * @param call The invocation.
 * @param summary Receives the summary.
 * @return A failure result when the capture is unreadable, or an empty optional
 * on success.
 */
[[nodiscard]] std::optional<OpResult> load_summary(const Context& context,
                                                   std::string_view text,
                                                   const Invocation& call,
                                                   ProfileSummary& summary) {
    const std::filesystem::path path = resolve(context, text);
    try {
        const ProfileCapture capture = load_profile_capture(path);
        const auto skip =
            static_cast<std::size_t>(std::stoull(call.option_or("skip", "0")));
        summary = summarize_profile(capture, skip);
        return std::nullopt;
    } catch (const std::exception& problem) {
        return failed(ExitCode::Document, "profile_unreadable", problem.what(),
                      path.generic_string(), {});
    }
}

/**
 * @brief Converts a frame time to a frame rate.
 * @param milliseconds The frame time; zero or less gives zero.
 */
[[nodiscard]] double frames_per_second(double milliseconds) {
    constexpr double milliseconds_per_second = 1000.0;
    return milliseconds > 0.0 ? milliseconds_per_second / milliseconds : 0.0;
}

/**
 * @brief Describes a frame time distribution as a row with percentiles and
 * frame rates.
 * @param path The row label.
 * @param values The distribution.
 * @param frames The number of frames.
 */
[[nodiscard]] Value distribution_row(std::string_view path,
                                     const ProfileDistribution& values,
                                     std::size_t frames) {
    Value row = Value::object();
    row.set("path", std::string{path});
    row.set("track", "frame");
    row.set("mean_ms", rounded(values.mean_ms));
    row.set("self_ms", rounded(values.mean_ms));
    row.set("stddev_ms", rounded(values.stddev_ms));
    row.set("p50_ms", rounded(values.p50_ms));
    row.set("p95_ms", rounded(values.p95_ms));
    row.set("p99_ms", rounded(values.p99_ms));
    row.set("max_ms", rounded(values.max_ms));
    row.set("calls", static_cast<std::int64_t>(frames));
    row.set("fps", rounded(frames_per_second(values.mean_ms)));
    row.set("fps_1pct_low", rounded(frames_per_second(values.p99_ms)));
    return row;
}

/**
 * @brief Reports whether the --track option includes a track.
 * @param call The invocation.
 * @param track The track.
 */
[[nodiscard]] bool track_selected(const Invocation& call, ProfileTrack track) {
    const std::string wanted = call.option_or("track", "all");
    return wanted == "all" || wanted == track_name(track);
}

/**
 * @brief Returns the statistic that the --sort option names; the mean by
 * default.
 * @param statistic The zone statistic.
 * @param key The sort key.
 */
[[nodiscard]] double sort_key(const ProfileStatistic& statistic,
                              std::string_view key) {
    if (key == "self") {
        return statistic.self_ms;
    }
    if (key == "p95") {
        return statistic.p95_ms;
    }
    if (key == "p99") {
        return statistic.p99_ms;
    }
    if (key == "max") {
        return statistic.max_ms;
    }
    return statistic.mean_ms;
}

/**
 * @brief Selects the zones of the chosen tracks, ordered by --sort and limited
 * by --top.
 * @param summary The capture summary.
 * @param call The invocation.
 * @return The zones in tree order, or sorted descending when a sort key is
 * given.
 */
[[nodiscard]] std::vector<const ProfileStatistic*>
ranked_zones(const ProfileSummary& summary, const Invocation& call) {
    std::vector<const ProfileStatistic*> zones;
    for (const ProfileStatistic& statistic : summary.zones) {
        if (track_selected(call, statistic.track)) {
            zones.push_back(&statistic);
        }
    }
    const std::string key = call.option_or("sort", "tree");
    if (key != "tree") {
        std::ranges::stable_sort(zones, [&key](const ProfileStatistic* a,
                                               const ProfileStatistic* b) {
            return sort_key(*a, key) > sort_key(*b, key);
        });
    }
    const auto top =
        static_cast<std::size_t>(std::stoull(call.option_or("top", "0")));
    if (top != 0 && zones.size() > top) {
        zones.resize(top);
    }
    return zones;
}

/** @brief The timing statistics of one zone used for comparison. */
struct Timing {
    double mean_ms{};
    double p95_ms{};
    double stddev_ms{};
    double frames{};
};

/**
 * @brief Collects the frame and every zone's timing, keyed by track and path.
 * @param summary The capture summary.
 */
[[nodiscard]] std::map<std::string, Timing>
timings_of(const ProfileSummary& summary) {
    std::map<std::string, Timing> timings;
    const auto frames = static_cast<double>(summary.frames);
    timings.emplace("frame", Timing{summary.frame.mean_ms, summary.frame.p95_ms,
                                    summary.frame.stddev_ms, frames});
    for (const ProfileStatistic& statistic : summary.zones) {
        timings.emplace(std::string{track_name(statistic.track)} + ":" +
                            statistic.path,
                        Timing{statistic.mean_ms, statistic.p95_ms,
                               statistic.stddev_ms, frames});
    }
    return timings;
}

/**
 * @brief The thresholds that decide whether a timing difference counts as a
 * change.
 */
struct ChangeRule {
    double threshold_percent{};
    double floor_ms{};
    double sigma{};
};

/**
 * @brief Returns the variance of the mean frame time, or zero without frames.
 * @param timing The timing.
 */
[[nodiscard]] double standard_error(const Timing& timing) {
    return timing.frames > 0.0
               ? timing.stddev_ms * timing.stddev_ms / timing.frames
               : 0.0;
}

/**
 * @brief Returns the difference that is within measurement noise.
 * @param base The baseline timing.
 * @param other The compared timing.
 * @param rule The change rule supplying the sigma multiple.
 */
[[nodiscard]] double noise_band(const Timing& base, const Timing& other,
                                const ChangeRule& rule) {
    return rule.sigma * std::sqrt(standard_error(base) + standard_error(other));
}

/**
 * @brief Classifies a zone as new, gone, same, slower or faster.
 * @param base The baseline timing, absent for a new zone.
 * @param other The compared timing, absent for a removed zone.
 * @param rule The change rule.
 */
[[nodiscard]] std::string verdict(const std::optional<Timing>& base,
                                  const std::optional<Timing>& other,
                                  const ChangeRule& rule) {
    if (!base.has_value()) {
        return "new";
    }
    if (!other.has_value()) {
        return "gone";
    }
    const double delta = other->mean_ms - base->mean_ms;
    if (std::abs(delta) < rule.floor_ms || base->mean_ms <= 0.0 ||
        std::abs(delta) <= noise_band(*base, *other, rule)) {
        return "same";
    }
    const double change = delta / base->mean_ms * percent;
    if (change > rule.threshold_percent) {
        return "slower";
    }
    if (change < -rule.threshold_percent) {
        return "faster";
    }
    return "same";
}

/**
 * @brief Builds the slash-separated ancestor path of each zone.
 * @param capture The capture holding the names.
 * @param zones The zones in capture order, with parents before children.
 */
[[nodiscard]] std::vector<std::string>
zone_paths(const ProfileCapture& capture, std::span<const ProfileZone> zones) {
    std::vector<std::string> paths(zones.size());
    for (std::size_t index = 0; index < zones.size(); ++index) {
        const std::int32_t parent = zones[index].parent;
        const std::string name{capture.name(zones[index].name)};
        paths[index] =
            parent >= 0 && static_cast<std::size_t>(parent) < index
                ? paths[static_cast<std::size_t>(parent)] + "/" + name
                : name;
    }
    return paths;
}

/**
 * @brief Appends one row per distinct zone path with its total time and call
 * count.
 * @param out The array of rows.
 * @param capture The capture holding the names.
 * @param section The section name of the rows.
 * @param zones The zones.
 */
void push_zone_rows(Value& out, const ProfileCapture& capture,
                    std::string_view section,
                    std::span<const ProfileZone> zones) {
    const std::vector<std::string> paths = zone_paths(capture, zones);
    std::vector<std::string> order;
    std::map<std::string, std::pair<double, std::int64_t>> totals;
    for (std::size_t index = 0; index < zones.size(); ++index) {
        auto [entry, inserted] = totals.try_emplace(paths[index], 0.0, 0);
        if (inserted) {
            order.push_back(paths[index]);
        }
        entry->second.first += zones[index].duration_ms;
        ++entry->second.second;
    }
    for (const std::string& path : order) {
        const auto& [ms, calls] = totals.at(path);
        Value row = Value::object();
        row.set("section", std::string{section});
        row.set("path", path);
        row.set("ms", rounded(ms));
        row.set("calls", calls);
        out.push(std::move(row));
    }
}

} // namespace

OpResult profile_summary(Context& context, const Invocation& call) {
    ProfileSummary summary;
    if (std::optional<OpResult> failure =
            load_summary(context, call.argument(0), call, summary)) {
        return std::move(*failure);
    }
    Value out = Value::array();
    out.push(distribution_row("frame", summary.frame, summary.frames));
    if (summary.gpu.mean_ms > 0.0) {
        out.push(distribution_row("gpu frame", summary.gpu, summary.frames));
    }
    for (const ProfileStatistic* entry : ranked_zones(summary, call)) {
        const ProfileStatistic& statistic = *entry;
        Value row = Value::object();
        row.set("path", statistic.path);
        row.set("track", std::string{track_name(statistic.track)});
        row.set("mean_ms", rounded(statistic.mean_ms));
        row.set("self_ms", rounded(statistic.self_ms));
        row.set("stddev_ms", rounded(statistic.stddev_ms));
        row.set("p50_ms", rounded(statistic.p50_ms));
        row.set("p95_ms", rounded(statistic.p95_ms));
        row.set("p99_ms", rounded(statistic.p99_ms));
        row.set("max_ms", rounded(statistic.max_ms));
        row.set("calls", rounded(statistic.calls));
        out.push(std::move(row));
    }
    return rows(std::move(out));
}

OpResult profile_startup(Context& context, const Invocation& call) {
    const std::filesystem::path path = resolve(context, call.argument(0));
    ProfileCapture capture;
    try {
        capture = load_profile_capture(path);
    } catch (const std::exception& problem) {
        return failed(ExitCode::Document, "profile_unreadable", problem.what(),
                      path.generic_string(), {});
    }
    Value out = Value::array();
    if (capture.startup.has_value()) {
        Value total = Value::object();
        total.set("section", "startup");
        total.set("path", "startup");
        total.set("ms", rounded(capture.startup->duration_ms));
        out.push(std::move(total));
        push_zone_rows(out, capture, "startup", capture.startup->cpu);
        push_zone_rows(out, capture, "startup workers",
                       capture.startup->workers);
    }
    if (!capture.frames.empty()) {
        const ProfileFrame& first = capture.frames.front();
        Value total = Value::object();
        total.set("section", "first frame");
        total.set("path", "frame");
        total.set("ms", rounded(first.duration_ms));
        out.push(std::move(total));
        push_zone_rows(out, capture, "first frame", first.cpu);
        push_zone_rows(out, capture, "first frame gpu", first.gpu);
    }
    std::vector<double> warmup;
    for (const ProfileFrame& frame : capture.frames) {
        if (frame.warmup) {
            warmup.push_back(frame.duration_ms);
        }
    }
    if (!warmup.empty()) {
        const auto slowest = std::ranges::max_element(warmup);
        Value row = Value::object();
        row.set("section", "warmup");
        row.set("path", "slowest warm-up frame");
        row.set("ms", rounded(*slowest));
        out.push(std::move(row));
        Value count = Value::object();
        count.set("section", "warmup");
        count.set("path", "warm-up frames");
        count.set("ms", static_cast<std::int64_t>(warmup.size()));
        out.push(std::move(count));
    }
    return rows(std::move(out));
}

OpResult profile_counters(Context& context, const Invocation& call) {
    ProfileSummary summary;
    if (std::optional<OpResult> failure =
            load_summary(context, call.argument(0), call, summary)) {
        return std::move(*failure);
    }
    Value out = Value::array();
    for (const ProfileCounterStatistic& counter : summary.counters) {
        Value row = Value::object();
        row.set("counter", counter.name);
        row.set("mean", rounded(counter.mean));
        row.set("min", rounded(counter.min));
        row.set("max", rounded(counter.max));
        row.set("last", rounded(counter.last));
        out.push(std::move(row));
    }
    return rows(std::move(out));
}

OpResult profile_compare(Context& context, const Invocation& call) {
    ProfileSummary base;
    if (std::optional<OpResult> failure =
            load_summary(context, call.argument(0), call, base)) {
        return std::move(*failure);
    }
    ProfileSummary other;
    if (std::optional<OpResult> failure =
            load_summary(context, call.argument(1), call, other)) {
        return std::move(*failure);
    }
    const ChangeRule rule{std::stod(call.option_or("threshold", "5")),
                          std::stod(call.option_or("floor", "0.05")),
                          std::stod(call.option_or("sigma", "3"))};
    const std::map<std::string, Timing> before = timings_of(base);
    const std::map<std::string, Timing> after = timings_of(other);
    std::map<std::string,
             std::pair<std::optional<Timing>, std::optional<Timing>>>
        joined;
    for (const auto& [key, timing] : before) {
        joined[key].first = timing;
    }
    for (const auto& [key, timing] : after) {
        joined[key].second = timing;
    }
    std::vector<std::pair<double, Value>> ordered;
    bool regressed = false;
    for (const auto& [key, pair] : joined) {
        const Timing base_timing = pair.first.value_or(Timing{});
        const Timing other_timing = pair.second.value_or(Timing{});
        const double delta = other_timing.mean_ms - base_timing.mean_ms;
        const std::string status = verdict(pair.first, pair.second, rule);
        regressed = regressed || (status == "slower" && key == "frame");
        Value row = Value::object();
        row.set("path", key);
        row.set("status", status);
        row.set("base_mean_ms", rounded(base_timing.mean_ms));
        row.set("other_mean_ms", rounded(other_timing.mean_ms));
        row.set("delta_ms", rounded(delta));
        row.set("delta_percent",
                base_timing.mean_ms > 0.0
                    ? rounded(delta / base_timing.mean_ms * percent)
                    : 0.0);
        row.set("noise_ms",
                rounded(noise_band(base_timing, other_timing, rule)));
        row.set("base_p95_ms", rounded(base_timing.p95_ms));
        row.set("other_p95_ms", rounded(other_timing.p95_ms));
        ordered.emplace_back(std::abs(delta), std::move(row));
    }
    std::ranges::stable_sort(ordered, [](const auto& a, const auto& b) {
        return a.first > b.first;
    });
    Value out = Value::array();
    for (auto& entry : ordered) {
        out.push(std::move(entry.second));
    }
    OpResult result = rows(std::move(out));
    if (regressed && call.flag("fail-on-regression")) {
        result.failure = Failure{ExitCode::Validation,
                                 "profile_regressed",
                                 "The frame is slower than the base capture",
                                 {},
                                 {}};
    }
    return result;
}

OpResult profile_trace(Context& context, const Invocation& call) {
    const std::filesystem::path source = resolve(context, call.argument(0));
    const std::filesystem::path target = resolve(context, call.argument(1));
    Value out = Value::object();
    out.set("capture", source.generic_string());
    out.set("output", target.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Trace");
    }
    std::string trace;
    try {
        trace = profile_trace_json(load_profile_capture(source));
    } catch (const std::exception& problem) {
        return failed(ExitCode::Document, "profile_unreadable", problem.what(),
                      source.generic_string(), {});
    }
    std::ofstream file{target, std::ios::binary};
    file << trace;
    if (!file) {
        return failed(ExitCode::Operation, "write_failed",
                      "Could not write " + target.generic_string());
    }
    out.set("command", "Trace");
    return fields(std::move(out));
}

} // namespace voxel::cli
