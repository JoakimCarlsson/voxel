#include "report.hpp"

#include <algorithm>
#include <cstdio>
#include <exception>
#include <string>
#include <voxel/profile_capture.hpp>

namespace voxel::bench {

namespace {

constexpr std::size_t top_zone_count = 8;

/** The time one named zone or pass costs. */
struct ZoneCost {
    std::string name;
    double self_ms{};
};

/** Profile measurements of one stage. */
struct StageMetrics {
    ProfileDistribution frame{};
    ProfileDistribution gpu{};
    double physics_ms{};
    double destruction_ms{};
    double colliders_ms{};
    double render_frame_ms{};
    double awake_bodies{};
    double contacts{};
    double grids{};
    double voxel_cells{};
    double lights{};
    std::vector<ZoneCost> top_zones;
    std::vector<ZoneCost> top_passes;
};

/** Sums the mean time of the zones with a name on a track. */
double zone_ms(const ProfileSummary& summary, std::string_view name,
               ProfileTrack track) {
    double total{};
    for (const ProfileStatistic& zone : summary.zones) {
        if (zone.track == track && zone.name == name) {
            total += zone.mean_ms;
        }
    }
    return total;
}

/** Returns the mean of a named counter, or zero when it is absent. */
double counter_mean(const ProfileSummary& summary, std::string_view name) {
    for (const ProfileCounterStatistic& counter : summary.counters) {
        if (counter.name == name) {
            return counter.mean;
        }
    }
    return 0.0;
}

/**
 * Measures a stage from the capture; empty when the stage is not in it.
 */
StageMetrics measure(const ProfileCapture& capture, const StageRecord& stage) {
    const std::size_t first = find_stage_slot(capture, stage);
    StageMetrics metrics{};
    if (first == capture.frames.size()) {
        return metrics;
    }
    const ProfileSummary summary = summarize_profile(
        capture, first, static_cast<std::size_t>(stage.frames));
    metrics.frame = summary.frame;
    metrics.gpu = summary.gpu;
    metrics.physics_ms = zone_ms(summary, "physics", ProfileTrack::Cpu);
    metrics.destruction_ms =
        zone_ms(summary, "voxel destruction", ProfileTrack::Cpu);
    metrics.colliders_ms =
        zone_ms(summary, "voxel colliders", ProfileTrack::Cpu);
    metrics.render_frame_ms =
        zone_ms(summary, "build render frame", ProfileTrack::Cpu);
    metrics.awake_bodies = counter_mean(summary, "physics/awake bodies");
    metrics.contacts = counter_mean(summary, "physics/contacts");
    metrics.grids = counter_mean(summary, "render/grids");
    metrics.voxel_cells = counter_mean(summary, "render/voxel cells");
    metrics.lights = counter_mean(summary, "render/lights");
    std::vector<ZoneCost> costs;
    for (const ProfileStatistic& zone : summary.zones) {
        if (zone.track == ProfileTrack::Cpu && zone.depth > 0) {
            costs.push_back({zone.name, zone.self_ms});
        }
    }
    std::ranges::sort(costs, [](const ZoneCost& a, const ZoneCost& b) {
        return a.self_ms > b.self_ms;
    });
    costs.resize(std::min<std::size_t>(costs.size(), top_zone_count));
    metrics.top_zones = std::move(costs);
    std::vector<ZoneCost> passes;
    for (const ProfileStatistic& zone : summary.zones) {
        if (zone.track == ProfileTrack::Gpu && zone.depth == 1) {
            passes.push_back({zone.name, zone.mean_ms});
        }
    }
    std::ranges::sort(passes, [](const ZoneCost& a, const ZoneCost& b) {
        return a.self_ms > b.self_ms;
    });
    passes.resize(std::min<std::size_t>(passes.size(), top_zone_count));
    metrics.top_passes = std::move(passes);
    return metrics;
}

/** Prints the per-stage table, heaviest zones, checksum and score. */
void print_table(const ReportContext& context,
                 const std::vector<StageRecord>& stages,
                 const std::vector<StageMetrics>& metrics, std::uint32_t score,
                 const ScenarioResult& result) {
    std::printf("\n%s (%s)\n", std::string{context.scenario}.c_str(),
                std::string{context.unit}.c_str());
    std::printf("%7s %9s %8s %8s %8s %8s %8s %8s %8s %8s %8s %8s %10s\n",
                "level", "units", "frame", "p95", "gpu", "physics", "destroy",
                "collider", "build", "awake", "grids", "lights", "cells");
    for (std::size_t i = 0; i < stages.size(); ++i) {
        const StageMetrics& m = metrics[i];
        std::printf("%7u %9u %8.2f %8.2f %8.2f %8.2f %8.2f %8.2f %8.2f %8.0f "
                    "%8.0f %8.0f %10.0f  %s\n",
                    stages[i].level, stages[i].units, m.frame.mean_ms,
                    m.frame.p95_ms, m.gpu.mean_ms, m.physics_ms,
                    m.destruction_ms, m.colliders_ms, m.render_frame_ms,
                    m.awake_bodies, m.grids, m.lights, m.voxel_cells,
                    stages[i].note.c_str());
    }
    if (!metrics.empty()) {
        std::printf("heaviest GPU passes at level %u (ms):",
                    stages.back().level);
        for (const ZoneCost& pass : metrics.back().top_passes) {
            std::printf("  %s %.2f", pass.name.c_str(), pass.self_ms);
        }
        std::printf("\n");
        std::printf("heaviest CPU zones at level %u (self ms):",
                    stages.back().level);
        for (const ZoneCost& zone : metrics.back().top_zones) {
            std::printf("  %s %.2f", zone.name.c_str(), zone.self_ms);
        }
        std::printf("\n");
    }
    if (!stages.empty()) {
        std::printf("state checksum %.6f  threads %u  solver lanes %u\n",
                    stages.back().checksum, context.options.threads,
                    context.solver_lanes);
    }
    if (result.fixed) {
        std::printf("score: %.1f fps at the slowest condition\n", result.units);
        return;
    }
    std::printf("score: %u %s within %.2f ms\n", score,
                std::string{context.unit}.c_str(), context.options.budget_ms);
}

/**
 * Writes the scenario report as a JSON file in the output directory.
 */
void write_json(const ReportContext& context,
                const std::vector<StageRecord>& stages,
                const std::vector<StageMetrics>& metrics, std::uint32_t score,
                const Analysis& analysis) {
    std::filesystem::create_directories(context.output);
    const std::filesystem::path path =
        context.output /
        (std::string{context.scenario} + context.file_suffix + ".json");
    std::FILE* file = std::fopen(path.string().c_str(), "w");
    if (file == nullptr) {
        std::fprintf(stderr, "cannot write %s\n", path.string().c_str());
        return;
    }
    std::fprintf(file,
                 "{\n  \"scenario\": \"%s\",\n  \"unit\": \"%s\",\n  "
                 "\"fixed\": %s,\n  "
                 "\"budget_ms\": %.3f,\n  \"stage_frames\": %u,\n  "
                 "\"display\": \"%s\",\n  \"width\": %u,\n  \"height\": %u,\n  "
                 "\"window_width\": %u,\n  \"window_height\": %u,\n  "
                 "\"headless\": %s,\n  "
                 "\"vsync\": %s,\n  \"threads\": %u,\n  \"lanes\": %u,\n  "
                 "\"solver_lanes\": %u,\n  \"sleeping\": %s,\n  "
                 "\"continuous\": %s,\n  \"score\": %u,\n  \"stages\": [\n",
                 std::string{context.scenario}.c_str(),
                 std::string{context.unit}.c_str(),
                 context.fixed ? "true" : "false", context.options.budget_ms,
                 context.options.stage_frames, context.display_mode.c_str(),
                 context.width, context.height, context.window_width,
                 context.window_height, context.headless ? "true" : "false",
                 context.vsync ? "true" : "false", context.options.threads,
                 context.options.lanes, context.solver_lanes,
                 context.options.sleeping ? "true" : "false",
                 context.options.continuous ? "true" : "false", score);
    for (std::size_t i = 0; i < stages.size(); ++i) {
        const StageMetrics& m = metrics[i];
        std::fprintf(
            file,
            "    {\"level\": %u, \"units\": %u, \"passed\": %s, "
            "\"wall_mean_ms\": %.4f, \"wall_p95_ms\": %.4f, "
            "\"wall_max_ms\": %.4f, \"checksum\": %.6f, \"note\": \"%s\", "
            "\"frame_mean_ms\": %.4f, "
            "\"frame_p95_ms\": %.4f, \"frame_p99_ms\": %.4f, "
            "\"frame_max_ms\": %.4f, \"gpu_mean_ms\": %.4f, "
            "\"gpu_p95_ms\": %.4f, \"physics_ms\": %.4f, "
            "\"destruction_ms\": %.4f, \"colliders_ms\": %.4f, "
            "\"build_render_frame_ms\": %.4f, \"awake_bodies\": %.1f, "
            "\"contacts\": %.1f, \"grids\": %.1f, \"lights\": %.1f, "
            "\"voxel_cells\": %.1f",
            stages[i].level, stages[i].units,
            stages[i].passed ? "true" : "false", stages[i].wall_mean_ms,
            stages[i].wall_p95_ms, stages[i].wall_max_ms, stages[i].checksum,
            stages[i].note.c_str(), m.frame.mean_ms, m.frame.p95_ms,
            m.frame.p99_ms, m.frame.max_ms, m.gpu.mean_ms, m.gpu.p95_ms,
            m.physics_ms, m.destruction_ms, m.colliders_ms, m.render_frame_ms,
            m.awake_bodies, m.contacts, m.grids, m.lights, m.voxel_cells);
        std::fprintf(file, ", \"top_zones\": [");
        for (std::size_t z = 0; z < m.top_zones.size(); ++z) {
            std::fprintf(file, "%s{\"name\": \"%s\", \"self_ms\": %.4f}",
                         z == 0 ? "" : ", ", m.top_zones[z].name.c_str(),
                         m.top_zones[z].self_ms);
        }
        std::fprintf(file, "], \"top_gpu_passes\": [");
        for (std::size_t z = 0; z < m.top_passes.size(); ++z) {
            std::fprintf(file, "%s{\"name\": \"%s\", \"ms\": %.4f}",
                         z == 0 ? "" : ", ", m.top_passes[z].name.c_str(),
                         m.top_passes[z].self_ms);
        }
        std::fprintf(file, "]}%s\n", i + 1 < stages.size() ? "," : "");
    }
    std::fprintf(file, "  ],\n  \"analysis\": %s\n}\n",
                 analysis_json(analysis).c_str());
    std::fclose(file);
    std::printf("wrote %s\n", path.string().c_str());
}

} // namespace

Analysis write_report(const ReportContext& base, const ProfileCapture& capture,
                      const ScenarioResult& result) {
    ReportContext context = base;
    context.scenario = result.name;
    context.unit = result.unit;
    context.solver_lanes = result.solver_lanes;
    context.fixed = result.fixed;
    std::vector<StageMetrics> metrics;
    metrics.reserve(result.stages.size());
    for (const StageRecord& stage : result.stages) {
        metrics.push_back(measure(capture, stage));
    }
    const Analysis analysis =
        analyse(capture, result, context.options.budget_ms);
    print_table(context, result.stages, metrics, result.score, result);
    print_analysis(analysis, result.unit);
    write_json(context, result.stages, metrics, result.score, analysis);
    return analysis;
}

} // namespace voxel::bench
