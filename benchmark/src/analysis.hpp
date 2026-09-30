#pragma once

#include "benchmark_app.hpp"

#include <string>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel::bench {

struct ZoneTrend {
    std::string name;
    double ms{};
    double share{};
    double exponent{};
    bool has_exponent{};
};

struct WorstFrame {
    double ms{};
    std::string zone;
    double zone_ms{};
};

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

[[nodiscard]] std::size_t find_stage_slot(const ProfileCapture& capture,
                                          const StageRecord& stage);
[[nodiscard]] Analysis analyse(const ProfileCapture& capture,
                               const ScenarioResult& result, double budget_ms);
void print_analysis(const Analysis& analysis, const std::string& unit);
[[nodiscard]] std::string analysis_json(const Analysis& analysis);

} // namespace voxel::bench
