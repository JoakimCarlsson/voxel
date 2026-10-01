#include "analysis.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <map>
#include <string_view>

namespace voxel::bench {

namespace {

constexpr std::size_t listed_zones = 6;
constexpr double minimum_fit_ms = 0.05;
constexpr double spike_factor = 3.0;
constexpr double spike_floor_ms = 2.0;

/** Milliseconds per zone name. */
using ZoneTable = std::map<std::string, double>;

/** Sums the self time of nested CPU zones by name. */
ZoneTable cpu_self_ms(const ProfileSummary& summary) {
    ZoneTable table;
    for (const ProfileStatistic& zone : summary.zones) {
        if (zone.track == ProfileTrack::Cpu && zone.depth > 0) {
            table[zone.name] += zone.self_ms;
        }
    }
    return table;
}

/** Sums the mean time of top-level GPU passes by name. */
ZoneTable gpu_pass_ms(const ProfileSummary& summary) {
    ZoneTable table;
    for (const ProfileStatistic& zone : summary.zones) {
        if (zone.track == ProfileTrack::Gpu && zone.depth == 1) {
            table[zone.name] += zone.mean_ms;
        }
    }
    return table;
}

/** Averages the per-frame time spent in root worker zones over a span of
 * frames. */
double worker_jobs(const ProfileCapture& capture, std::size_t first,
                   std::size_t count) {
    double total{};
    std::size_t frames{};
    const std::size_t end = std::min(capture.frames.size(), first + count);
    for (std::size_t slot = first; slot < end; ++slot) {
        for (const ProfileZone& zone : capture.frames[slot].workers) {
            total += zone.parent < 0 ? zone.duration_ms : 0.0;
        }
        ++frames;
    }
    return frames > 0 ? total / static_cast<double>(frames) : 0.0;
}

/** Finds a counter statistic by name, or returns null. */
const ProfileCounterStatistic* find_counter(const ProfileSummary& summary,
                                            std::string_view name) {
    for (const ProfileCounterStatistic& counter : summary.counters) {
        if (counter.name == name) {
            return &counter;
        }
    }
    return nullptr;
}

/** Returns the mean of a named counter, or zero when it is absent. */
double counter_mean(const ProfileSummary& summary, std::string_view name) {
    const ProfileCounterStatistic* counter = find_counter(summary, name);
    return counter != nullptr ? counter->mean : 0.0;
}

/** Returns the maximum of a named counter, or zero when it is absent. */
double counter_max(const ProfileSummary& summary, std::string_view name) {
    const ProfileCounterStatistic* counter = find_counter(summary, name);
    return counter != nullptr ? counter->max : 0.0;
}

/** A fitted power-law exponent and whether the fit was possible. */
struct Fit {
    double exponent{};
    bool valid{};
};

/** Fits time against load as a power law by least squares in log space; needs
 * three usable points. */
Fit power_fit(const std::vector<std::pair<double, double>>& points) {
    std::vector<std::pair<double, double>> usable;
    for (const auto& [units, ms] : points) {
        if (units > 0.0 && ms >= minimum_fit_ms) {
            usable.emplace_back(std::log(units), std::log(ms));
        }
    }
    if (usable.size() < 3) {
        return {};
    }
    double mean_x{};
    double mean_y{};
    for (const auto& [x, y] : usable) {
        mean_x += x;
        mean_y += y;
    }
    mean_x /= static_cast<double>(usable.size());
    mean_y /= static_cast<double>(usable.size());
    double covariance{};
    double variance{};
    for (const auto& [x, y] : usable) {
        covariance += (x - mean_x) * (y - mean_y);
        variance += (x - mean_x) * (x - mean_x);
    }
    return variance > 1e-9 ? Fit{covariance / variance, true} : Fit{};
}

/**
 * Ranks zones by time, descending, and attaches each one's share and growth
 * exponent.
 * @param skip The zone name left out of the ranking.
 */
std::vector<ZoneTrend> rank(
    const ZoneTable& last, double frame_ms,
    const std::map<std::string, std::vector<std::pair<double, double>>>& series,
    std::string_view skip) {
    std::vector<ZoneTrend> trends;
    trends.reserve(last.size());
    for (const auto& [name, ms] : last) {
        if (name == skip) {
            continue;
        }
        ZoneTrend trend;
        trend.name = name;
        trend.ms = ms;
        trend.share = frame_ms > 0.0 ? ms / frame_ms : 0.0;
        const auto found = series.find(name);
        if (found != series.end()) {
            const Fit fit = power_fit(found->second);
            trend.exponent = fit.exponent;
            trend.has_exponent = fit.valid;
        }
        trends.push_back(std::move(trend));
    }
    std::ranges::sort(trends, {}, &ZoneTrend::ms);
    std::ranges::reverse(trends);
    trends.resize(std::min(trends.size(), listed_zones));
    return trends;
}

/** Finds the zone with the largest self time in a frame. */
WorstFrame worst_zone_in(const ProfileCapture& capture,
                         const ProfileFrame& frame) {
    std::vector<double> self(frame.cpu.size());
    for (std::size_t i = 0; i < frame.cpu.size(); ++i) {
        self[i] += frame.cpu[i].duration_ms;
        if (frame.cpu[i].parent >= 0) {
            self[static_cast<std::size_t>(frame.cpu[i].parent)] -=
                frame.cpu[i].duration_ms;
        }
    }
    WorstFrame worst;
    worst.ms = frame.duration_ms;
    for (std::size_t i = 0; i < frame.cpu.size(); ++i) {
        if (self[i] > worst.zone_ms) {
            worst.zone_ms = self[i];
            worst.zone = std::string{capture.name(frame.cpu[i].name)};
        }
    }
    return worst;
}

/** Builds the one-line summary naming the bound and its largest zone. */
std::string headline_for(const Analysis& analysis) {
    char text[96];
    const std::vector<ZoneTrend>& list =
        analysis.gpu_share >= 0.8 ? analysis.gpu_passes : analysis.cpu_zones;
    if (list.empty()) {
        return analysis.bound;
    }
    std::snprintf(text, sizeof text, "%s: %s %.0f%%", analysis.bound.c_str(),
                  list.front().name.c_str(), list.front().share * 100.0);
    return text;
}

} // namespace

std::size_t find_stage_slot(const ProfileCapture& capture,
                            const StageRecord& stage) {
    for (std::size_t slot = 0; slot < capture.frames.size(); ++slot) {
        if (capture.frames[slot].index == stage.first_frame) {
            return slot;
        }
    }
    return capture.frames.size();
}

Analysis analyse(const ProfileCapture& capture, const ScenarioResult& result,
                 double budget_ms) {
    Analysis analysis;
    std::map<std::string, std::vector<std::pair<double, double>>> cpu_series;
    std::map<std::string, std::vector<std::pair<double, double>>> gpu_series;
    ProfileSummary last_summary;
    ZoneTable last_cpu;
    ZoneTable last_gpu;
    ZoneTable last_cpu_kept;
    ZoneTable last_gpu_kept;
    std::size_t last_slot = capture.frames.size();
    const StageRecord* last_stage = nullptr;
    for (const StageRecord& stage : result.stages) {
        const std::size_t slot = find_stage_slot(capture, stage);
        if (slot >= capture.frames.size()) {
            continue;
        }
        const ProfileSummary summary = summarize_profile(
            capture, slot, static_cast<std::size_t>(stage.frames));
        last_cpu = cpu_self_ms(summary);
        last_gpu = gpu_pass_ms(summary);
        if (!result.fixed) {
            for (const auto& [name, ms] : last_cpu) {
                cpu_series[name].emplace_back(stage.units, ms);
            }
            for (const auto& [name, ms] : last_gpu) {
                gpu_series[name].emplace_back(stage.units, ms);
            }
        }
        if (!result.fixed || last_stage == nullptr ||
            stage.wall_mean_ms >= last_stage->wall_mean_ms) {
            last_summary = summary;
            last_slot = slot;
            last_stage = &stage;
            last_cpu_kept = last_cpu;
            last_gpu_kept = last_gpu;
        }
    }
    last_cpu = last_cpu_kept;
    last_gpu = last_gpu_kept;
    if (last_stage == nullptr) {
        analysis.bound = "no data";
        analysis.headline = analysis.bound;
        return analysis;
    }
    analysis.level = last_stage->level;
    analysis.units = last_stage->units;
    analysis.frame_ms = last_summary.frame.mean_ms;
    analysis.gpu_ms = last_summary.gpu.mean_ms;
    analysis.gpu_share =
        analysis.frame_ms > 0.0 ? analysis.gpu_ms / analysis.frame_ms : 0.0;
    const auto wait = last_cpu.find("present wait");
    analysis.present_wait_ms = wait != last_cpu.end() ? wait->second : 0.0;
    analysis.worker_job_ms = worker_jobs(
        capture, last_slot, static_cast<std::size_t>(last_stage->frames));
    if (analysis.gpu_share >= 0.8) {
        analysis.bound = "GPU-bound";
    } else if (analysis.gpu_share <= 0.5) {
        analysis.bound = "CPU-bound";
    } else {
        analysis.bound = "CPU and GPU balanced";
    }
    analysis.cpu_zones =
        rank(last_cpu, analysis.frame_ms, cpu_series, "present wait");
    analysis.gpu_passes =
        rank(last_gpu, analysis.frame_ms, gpu_series, "frame");
    analysis.resident_mb = counter_max(last_summary, "memory/resident MB");
    analysis.gpu_memory_mb =
        counter_max(last_summary, "gpu/device memory used MB");
    analysis.allocations_per_frame =
        counter_mean(last_summary, "memory/allocations");
    analysis.awake_bodies = counter_mean(last_summary, "physics/awake bodies");
    analysis.contacts = counter_mean(last_summary, "physics/contacts");
    analysis.colours = counter_mean(last_summary, "physics/contact colors");
    analysis.overflow_contacts =
        counter_mean(last_summary, "physics/overflow contacts");
    analysis.islands = counter_mean(last_summary, "physics/islands");

    std::vector<double> durations;
    std::size_t worst_slot = last_slot;
    double worst_ms = -1.0;
    const std::size_t end =
        std::min(capture.frames.size(),
                 last_slot + static_cast<std::size_t>(last_stage->frames));
    for (std::size_t slot = last_slot; slot < end; ++slot) {
        if (capture.frames[slot].warmup) {
            continue;
        }
        durations.push_back(capture.frames[slot].duration_ms);
        if (capture.frames[slot].duration_ms > worst_ms) {
            worst_ms = capture.frames[slot].duration_ms;
            worst_slot = slot;
        }
    }
    if (!durations.empty()) {
        std::vector<double> sorted = durations;
        std::ranges::sort(sorted);
        const double median = sorted[sorted.size() / 2];
        double over{};
        for (const double duration : durations) {
            over += duration > budget_ms ? 1.0 : 0.0;
            analysis.spikes +=
                duration > std::max(spike_factor * median, spike_floor_ms) ? 1U
                                                                           : 0U;
        }
        analysis.over_budget_percent =
            100.0 * over / static_cast<double>(durations.size());
        analysis.worst = worst_zone_in(capture, capture.frames[worst_slot]);
    }
    analysis.headline = headline_for(analysis);
    return analysis;
}

void print_analysis(const Analysis& analysis, const std::string& unit) {
    if (analysis.bound == "no data") {
        return;
    }
    std::printf("analysis at level %u, %u %s, frame %.2f ms\n", analysis.level,
                analysis.units, unit.c_str(), analysis.frame_ms);
    std::printf("  bound        %s (GPU %.2f ms = %.0f%% of the frame, "
                "waiting for it %.2f ms)\n",
                analysis.bound.c_str(), analysis.gpu_ms,
                analysis.gpu_share * 100.0, analysis.present_wait_ms);
    std::printf("  workers      %.2f ms inside physics jobs per frame, summed "
                "over the worker threads; this includes spinning at stage "
                "barriers\n",
                analysis.worker_job_ms);
    std::printf("  CPU time     zone, self ms, share of frame, growth with "
                "load\n");
    for (const ZoneTrend& zone : analysis.cpu_zones) {
        if (zone.has_exponent) {
            std::printf("    %-24s %7.2f ms %4.0f%%   n^%.2f\n",
                        zone.name.c_str(), zone.ms, zone.share * 100.0,
                        zone.exponent);
        } else {
            std::printf("    %-24s %7.2f ms %4.0f%%\n", zone.name.c_str(),
                        zone.ms, zone.share * 100.0);
        }
    }
    std::printf("  GPU passes  ");
    for (const ZoneTrend& pass : analysis.gpu_passes) {
        std::printf(" %s %.2f (%.0f%%)", pass.name.c_str(), pass.ms,
                    pass.share * 100.0);
    }
    std::printf("\n");
    std::printf("  hitches      %.1f%% of frames over budget, %u spikes over "
                "3x the median, worst %.2f ms (%s %.2f ms)\n",
                analysis.over_budget_percent, analysis.spikes,
                analysis.worst.ms, analysis.worst.zone.c_str(),
                analysis.worst.zone_ms);
    std::printf("  memory       %.0f MB resident, %.0f MB on the GPU, %.0f "
                "allocations per frame\n",
                analysis.resident_mb, analysis.gpu_memory_mb,
                analysis.allocations_per_frame);
    std::printf("  physics      %.0f awake, %.0f contacts, %.0f colours, %.0f "
                "overflow (%.0f%% solved serially), %.0f islands\n",
                analysis.awake_bodies, analysis.contacts, analysis.colours,
                analysis.overflow_contacts,
                analysis.contacts > 0.0
                    ? 100.0 * analysis.overflow_contacts / analysis.contacts
                    : 0.0,
                analysis.islands);
}

namespace {

/** Serialises zone trends as a JSON array. */
std::string trend_json(const std::vector<ZoneTrend>& trends) {
    std::string text = "[";
    for (std::size_t i = 0; i < trends.size(); ++i) {
        const std::string exponent = trends[i].has_exponent
                                         ? std::to_string(trends[i].exponent)
                                         : std::string{"null"};
        char item[224];
        std::snprintf(item, sizeof item,
                      "%s{\"name\": \"%s\", \"ms\": %.4f, \"share\": %.4f, "
                      "\"exponent\": %s}",
                      i == 0 ? "" : ", ", trends[i].name.c_str(), trends[i].ms,
                      trends[i].share, exponent.c_str());
        text += item;
    }
    return text + "]";
}

} // namespace

std::string analysis_json(const Analysis& analysis) {
    char head[512];
    std::snprintf(
        head, sizeof head,
        "{\"level\": %u, \"units\": %u, \"bound\": \"%s\", \"headline\": "
        "\"%s\", \"frame_ms\": %.4f, \"gpu_ms\": %.4f, \"gpu_share\": %.4f, "
        "\"present_wait_ms\": %.4f, \"worker_job_ms\": %.4f, "
        "\"over_budget_percent\": %.2f, \"spikes\": %u, \"worst_frame_ms\": "
        "%.3f, \"worst_frame_zone\": \"%s\", \"worst_frame_zone_ms\": %.3f, ",
        analysis.level, analysis.units, analysis.bound.c_str(),
        analysis.headline.c_str(), analysis.frame_ms, analysis.gpu_ms,
        analysis.gpu_share, analysis.present_wait_ms, analysis.worker_job_ms,
        analysis.over_budget_percent, analysis.spikes, analysis.worst.ms,
        analysis.worst.zone.c_str(), analysis.worst.zone_ms);
    char tail[384];
    std::snprintf(
        tail, sizeof tail,
        "\"resident_mb\": %.1f, \"gpu_memory_mb\": %.1f, "
        "\"allocations_per_frame\": %.1f, \"awake_bodies\": %.1f, "
        "\"contacts\": %.1f, \"colours\": %.1f, \"overflow_contacts\": "
        "%.1f, \"islands\": %.1f}",
        analysis.resident_mb, analysis.gpu_memory_mb,
        analysis.allocations_per_frame, analysis.awake_bodies,
        analysis.contacts, analysis.colours, analysis.overflow_contacts,
        analysis.islands);
    return std::string{head} +
           "\"cpu_zones\": " + trend_json(analysis.cpu_zones) +
           ", \"gpu_passes\": " + trend_json(analysis.gpu_passes) + ", " + tail;
}

} // namespace voxel::bench
