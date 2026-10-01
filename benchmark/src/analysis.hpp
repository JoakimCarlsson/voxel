#pragma once

#include "benchmark_app.hpp"

#include <string>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel::bench {

/** One profiler zone with its time, share of the frame and growth with load. */
struct ZoneTrend {
    std::string name;
    double ms{};
    double share{};
    double exponent{};
    bool has_exponent{};
};

/** The slowest frame of a stage and the zone that cost the most in it. */
struct WorstFrame {
    double ms{};
    std::string zone;
    double zone_ms{};
};

/** Bottleneck analysis of the final stage of one scenario run. */
struct Analysis {
    std::uint32_t level{};
    std::uint32_t units{};
    double frame_ms{};
    double gpu_ms{};
    double gpu_share{};
    double present_wait_ms{};
    double worker_job_ms{};
    std::string bound;
    std::string headline;
    std::vector<ZoneTrend> cpu_zones;
    std::vector<ZoneTrend> gpu_passes;
    double over_budget_percent{};
    std::uint32_t spikes{};
    WorstFrame worst;
    double resident_mb{};
    double gpu_memory_mb{};
    double allocations_per_frame{};
    double awake_bodies{};
    double contacts{};
    double colours{};
    double overflow_contacts{};
    double islands{};
};

/**
 * Finds the capture frame slot at which a stage starts.
 * @param capture The recorded profile.
 * @param stage The stage whose first frame is looked up.
 * @return The slot index, or the number of captured frames when the stage is
 * absent.
 */
[[nodiscard]] std::size_t find_stage_slot(const ProfileCapture& capture,
                                          const StageRecord& stage);
/**
 * Analyses a scenario run against its profile capture.
 * @param capture The recorded profile.
 * @param result The scenario result whose stages are analysed.
 * @param budget_ms The frame time budget used to count frames over budget.
 * @return The bottleneck classification, ranked zones, hitches and counters.
 */
[[nodiscard]] Analysis analyse(const ProfileCapture& capture,
                               const ScenarioResult& result, double budget_ms);
/**
 * Prints the analysis to standard output; prints nothing when there is no data.
 * @param analysis The analysis to print.
 * @param unit The name of the scenario's load unit.
 */
void print_analysis(const Analysis& analysis, const std::string& unit);
/** Serialises the analysis as a JSON object. */
[[nodiscard]] std::string analysis_json(const Analysis& analysis);

} // namespace voxel::bench
