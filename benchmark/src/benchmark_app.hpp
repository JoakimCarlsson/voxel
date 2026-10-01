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

/** Returns the load of a scenario at a given level: the first load grown by the
 * scenario's growth factor. */
[[nodiscard]] std::uint32_t units_at_level(const Scenario& scenario,
                                           std::uint32_t level);

/** The application that runs the benchmark suite, shows the launcher and the
 * results. */
class BenchmarkApp final : public App {
  public:
    /** What the app was launched with. */
    struct Launch {
        BenchmarkSettings settings;
        bool interactive{};
        bool show_launcher{};
        bool headless{};
        std::filesystem::path capture;
        DisplayConfig initial_display;
    };

    /** Creates the app from its launch description. */
    explicit BenchmarkApp(Launch launch);

    /** Shows the launcher or starts the suite, depending on the launch. */
    void start(const AppContext& context) override;
    /** Advances the benchmark state machine by one frame. */
    void update(const AppContext& context, const FrameInfo& frame) override;
    /** Reports that the benchmark opens no audio device. */
    [[nodiscard]] bool plays_audio() const override;
    /** Reports that the benchmark plays no animation. */
    [[nodiscard]] bool plays_animation() const override;
    /** Reports whether the suite has finished and the app should quit. */
    [[nodiscard]] bool wants_exit() const override;

  private:
    /** The stages of the benchmark state machine. */
    enum class Phase : std::uint8_t {
        Menu,
        Settle,
        Intro,
        Running,
        Between,
        Results
    };

    /** Shows the launcher over the backdrop. */
    void show_menu(const AppContext& context);
    /** Builds the run list from the settings and starts the introduction. */
    void begin_suite(const AppContext& context);
    /** Switches the window mode and render resolution. */
    void apply_display(const DisplayConfig& display);
    /** Starts the current run, first switching the display when it differs. */
    void begin_scenario(const AppContext& context);
    /** Runs one frame of the current scenario and advances stages and runs when
     * they complete. */
    void run_frame(const AppContext& context, const FrameInfo& frame,
                   double frame_ms);
    /** Raises the scenario to the stage's load and records the stage. */
    void begin_stage(Scene& scene, std::uint64_t frame_index);
    /** Computes the stage timings and verdict and prints its line. */
    void finish_stage(const Scene& scene);
    /** Converts the finished stages into a scenario result. */
    void finish_scenario();
    /** Writes the suite reports and shows the results screen. */
    void show_results(const AppContext& context);
    /** Replaces the scene with an empty sky backdrop. */
    void show_backdrop(const AppContext& context);
    /** Creates the heads-up label in the user interface. */
    void create_hud(ui::Ui& ui);
    /** Orbits the camera around the scenario's shot. */
    void aim_camera(Scene& scene, double elapsed_seconds) const;
    /** Sets the heads-up text when the label exists. */
    void set_hud(const std::string& text);
    /** Shows the current run, level, frame time and body counts in the heads-up
     * label. */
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
