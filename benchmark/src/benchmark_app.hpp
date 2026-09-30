#pragma once

#include "scenario.hpp"
#include "settings.hpp"
#include "types.hpp"

#include <chrono>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::bench {

[[nodiscard]] std::uint32_t units_at_level(const Scenario& scenario,
                                           std::uint32_t level);

class BenchmarkApp final : public App {
  public:
    struct Launch {
        BenchmarkSettings settings;
        bool interactive{};
        bool show_launcher{};
        bool headless{};
        std::filesystem::path capture;
        DisplayConfig initial_display;
    };

    explicit BenchmarkApp(Launch launch);

    void start(const AppContext& context) override;
    void update(const AppContext& context, const FrameInfo& frame) override;
    [[nodiscard]] bool plays_audio() const override;
    [[nodiscard]] bool plays_animation() const override;
    [[nodiscard]] bool wants_exit() const override;

  private:
    enum class Phase : std::uint8_t {
        Menu,
        Settle,
        Intro,
        Running,
        Between,
        Results
    };

    void show_menu(const AppContext& context);
    void begin_suite(const AppContext& context);
    void apply_display(const DisplayConfig& display);
    void begin_scenario(const AppContext& context);
    void run_frame(const AppContext& context, const FrameInfo& frame,
                   double frame_ms);
    void begin_stage(Scene& scene, std::uint64_t frame_index);
    void finish_stage(const Scene& scene);
    void finish_scenario();
    void show_results(const AppContext& context);
    void show_backdrop(const AppContext& context);
    void create_hud(ui::Ui& ui);
    void aim_camera(Scene& scene, double elapsed_seconds) const;
    void set_hud(const std::string& text);
    void update_hud(const Scene& scene, double frame_ms);

    Launch launch_;
    BenchmarkSettings settings_;
    std::vector<RunSpec> runs_;
    BenchmarkOptions options_;
    DisplayConfig current_display_;
    DisplaySize run_window_{};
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
    bool run_requested_{};
    bool again_requested_{};
    std::uint32_t solver_lanes_{};
    ui::Label* hud_{};
};

} // namespace voxel::bench
