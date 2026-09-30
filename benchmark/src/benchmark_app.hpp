#pragma once

#include "scenario.hpp"

#include <chrono>
#include <cstdint>
#include <string>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::bench {

inline constexpr std::uint64_t spawn_frames = 2;

struct BenchmarkOptions {
    double budget_ms{1000.0 / 60.0};
    std::uint32_t stage_frames{300};
    std::uint32_t max_stages{24};
    std::uint32_t threads{};
    std::uint32_t lanes{};
    bool sleeping{true};
    bool continuous{true};
};

struct StageRecord {
    std::uint32_t level{};
    std::uint32_t units{};
    std::uint64_t first_frame{};
    std::uint64_t frames{};
    double wall_mean_ms{};
    double wall_p95_ms{};
    double wall_max_ms{};
    bool passed{};
    double checksum{};
    std::string note;
};

[[nodiscard]] std::uint32_t units_at_level(std::uint32_t first,
                                           std::uint32_t level);

class BenchmarkApp final : public App {
  public:
    BenchmarkApp(Scenario& scenario, BenchmarkOptions options);

    void start(const AppContext& context) override;
    void update(const AppContext& context, const FrameInfo& frame) override;
    [[nodiscard]] bool plays_audio() const override;
    [[nodiscard]] bool plays_animation() const override;
    [[nodiscard]] bool wants_exit() const override;

    [[nodiscard]] const std::vector<StageRecord>& stages() const noexcept;
    [[nodiscard]] std::uint32_t score() const noexcept;
    [[nodiscard]] std::uint32_t solver_lanes() const noexcept;

  private:
    void begin_stage(Scene& scene, std::uint64_t frame_index);
    void finish_stage(const Scene& scene);
    void aim_camera(Scene& scene, double elapsed_seconds) const;
    void update_hud(const Scene& scene, double frame_ms);

    Scenario& scenario_;
    BenchmarkOptions options_;
    std::vector<StageRecord> stages_;
    std::vector<double> samples_;
    std::uint32_t level_{};
    std::uint32_t units_{};
    std::uint64_t frames_in_stage_{};
    std::chrono::steady_clock::time_point last_frame_{};
    bool have_last_frame_{};
    bool finished_{};
    std::uint32_t solver_lanes_{};
    ui::Label* hud_{};
};

} // namespace voxel::bench
