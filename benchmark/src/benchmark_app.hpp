#pragma once

#include "scenario.hpp"

#include <chrono>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::bench {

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
    bool valid{true};
    double checksum{};
    std::string note;
};

struct RunSpec {
    std::string scenario;
    std::uint32_t threads{};
};

struct ScenarioResult {
    std::string name;
    std::uint32_t threads{};
    std::string unit;
    std::vector<StageRecord> stages;
    std::uint32_t score{};
    double units{};
    double points{};
    std::uint32_t solver_lanes{};
};

[[nodiscard]] std::uint32_t units_at_level(const Scenario& scenario,
                                           std::uint32_t level);

class BenchmarkApp final : public App {
  public:
    BenchmarkApp(std::vector<RunSpec> runs, BenchmarkOptions options,
                 bool interactive, bool sweep);

    void start(const AppContext& context) override;
    void update(const AppContext& context, const FrameInfo& frame) override;
    [[nodiscard]] bool plays_audio() const override;
    [[nodiscard]] bool plays_animation() const override;
    [[nodiscard]] bool wants_exit() const override;

    [[nodiscard]] const std::vector<ScenarioResult>& results() const noexcept;
    [[nodiscard]] bool completed() const noexcept;

  private:
    enum class Phase : std::uint8_t { Intro, Running, Between, Results };

    void begin_scenario(const AppContext& context);
    void run_frame(const AppContext& context, const FrameInfo& frame,
                   double frame_ms);
    void begin_stage(Scene& scene, std::uint64_t frame_index);
    void finish_stage(const Scene& scene);
    void finish_scenario();
    void show_results(const AppContext& context);
    void aim_camera(Scene& scene, double elapsed_seconds) const;
    void set_hud(const std::string& text);
    void update_hud(const Scene& scene, double frame_ms);

    std::vector<RunSpec> runs_;
    BenchmarkOptions options_;
    bool interactive_{};
    bool sweep_{};
    Phase phase_{Phase::Intro};
    std::uint64_t phase_frames_{};
    std::size_t index_{};
    std::unique_ptr<Scenario> scenario_;
    std::vector<ScenarioResult> results_;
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
