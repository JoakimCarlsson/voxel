#include "benchmark_app.hpp"

#include "analysis.hpp"
#include "launcher_screen.hpp"
#include "results_screen.hpp"
#include "scenarios/staging.hpp"
#include "scenes.hpp"
#include "scoring.hpp"
#include "suite_report.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <voxel/desktop.hpp>
#include <voxel/ui_container.hpp>

namespace voxel::bench {

namespace {

constexpr std::uint64_t intro_frames = 45;
constexpr std::uint64_t between_frames = 60;
constexpr std::uint64_t settle_frames = 75;

double state_checksum(const Scene& scene) {
    double checksum{};
    for (const RigidBodyHandle handle : scene.rigid_bodies()) {
        const RigidBody& body = scene.rigid_body(handle);
        const Vec3 p = body.position();
        const auto q = body.rotation();
        checksum += static_cast<double>(handle.index + 1) *
                    (p.x + 3.0 * p.y + 7.0 * p.z + 11.0 * q.x + 13.0 * q.y +
                     17.0 * q.z + 19.0 * q.w);
    }
    return checksum;
}

} // namespace

std::uint32_t units_at_level(const Scenario& scenario, std::uint32_t level) {
    const double scale =
        std::pow(scenario.growth(), static_cast<double>(level));
    return static_cast<std::uint32_t>(
        std::lround(static_cast<double>(scenario.first_units()) * scale));
}

BenchmarkApp::BenchmarkApp(Launch launch)
    : launch_{std::move(launch)}, settings_{launch_.settings},
      current_display_{launch_.initial_display} {}

void BenchmarkApp::start(const AppContext& context) {
    if (launch_.show_launcher) {
        show_menu(context);
    } else {
        begin_suite(context);
    }
}

void BenchmarkApp::create_hud(ui::Ui& ui) {
    ui.root().clear_children();
    auto& margin = ui.add<ui::MarginContainer>();
    margin.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    margin.add_constant_override("margin_left", 16.0F);
    margin.add_constant_override("margin_top", 16.0F);
    hud_ = &margin.add<ui::Label>();
}

void BenchmarkApp::show_backdrop(const AppContext& context) {
    Scene& scene = context.scene;
    clear_scene(scene);
    static_cast<void>(add_camera_and_sun(scene));
    scene.environment().set_background_mode(BackgroundMode::Sky);
    scene.camera(scene.current_camera())
        .look_at_from({0.0F, 12.0F, 40.0F}, {0.0F, 12.0F, 0.0F});
}

void BenchmarkApp::show_menu(const AppContext& context) {
    show_backdrop(context);
    context.ui.root().clear_children();
    hud_ = nullptr;
    build_launcher(context.ui, settings_,
                   {[this] { run_requested_ = true; }, [] { request_quit(); }});
    phase_ = Phase::Menu;
}

void BenchmarkApp::begin_suite(const AppContext& context) {
    runs_ = make_runs(settings_);
    options_ = make_options(settings_);
    options_.capture = launch_.capture;
    results_.clear();
    index_ = 0;
    show_backdrop(context);
    create_hud(context.ui);
    phase_ = Phase::Intro;
    phase_frames_ = 0;
}

void BenchmarkApp::update(const AppContext& context, const FrameInfo& frame) {
    const auto now = std::chrono::steady_clock::now();
    double frame_ms{};
    if (have_last_frame_) {
        frame_ms = std::chrono::duration<double, std::milli>(now - last_frame_)
                       .count();
    }
    last_frame_ = now;
    have_last_frame_ = true;
    switch (phase_) {
    case Phase::Menu:
        if (run_requested_) {
            run_requested_ = false;
            static_cast<void>(save_settings(user_settings_path(), settings_));
            begin_suite(context);
        }
        break;
    case Phase::Settle:
        set_hud("Switching display\n" + display_label(current_display_));
        if (++phase_frames_ >= settle_frames) {
            begin_scenario(context);
        }
        break;
    case Phase::Intro:
        set_hud("VOXEL BENCHMARK\n" + std::to_string(runs_.size()) + " runs");
        if (++phase_frames_ >= intro_frames) {
            begin_scenario(context);
        }
        break;
    case Phase::Running:
        run_frame(context, frame, frame_ms);
        break;
    case Phase::Between:
        set_hud("Next: " + runs_[index_].scenario);
        if (++phase_frames_ >= between_frames) {
            begin_scenario(context);
        }
        break;
    case Phase::Results:
        if (again_requested_) {
            again_requested_ = false;
            show_menu(context);
        }
        finished_ = !launch_.interactive;
        break;
    }
}

bool BenchmarkApp::plays_audio() const {
    return false;
}

bool BenchmarkApp::plays_animation() const {
    return false;
}

bool BenchmarkApp::wants_exit() const {
    return finished_;
}

void BenchmarkApp::apply_display(const DisplayConfig& display) {
    current_display_ = display;
    const DisplaySize size{static_cast<int>(display.width),
                           static_cast<int>(display.height)};
    static_cast<void>(set_display_mode(display.mode, size));
    set_render_resolution(
        display.mode == DisplayMode::Fullscreen ? size : DisplaySize{});
}

void BenchmarkApp::begin_scenario(const AppContext& context) {
    Scene& scene = context.scene;
    if (!launch_.headless && runs_[index_].display != current_display_) {
        apply_display(runs_[index_].display);
        phase_ = Phase::Settle;
        phase_frames_ = 0;
        return;
    }
    const DisplayConfig& wanted = runs_[index_].display;
    run_window_ = launch_.headless
                      ? DisplaySize{static_cast<int>(wanted.width),
                                    static_cast<int>(wanted.height)}
                      : window_size();
    if (!launch_.headless && wanted.mode != DisplayMode::Fullscreen &&
        (run_window_.width != static_cast<int>(wanted.width) ||
         run_window_.height != static_cast<int>(wanted.height))) {
        std::fprintf(stderr,
                     "warning: %s was requested but the window is %dx%d; "
                     "the window manager did not give that size\n",
                     display_label(wanted).c_str(), run_window_.width,
                     run_window_.height);
    }
    scenario_ = make_scenario(runs_[index_].scenario);
    clear_scene(scene);
    PhysicsSettings settings{};
    settings.worker_threads = runs_[index_].threads;
    settings.simd_lanes = options_.lanes;
    settings.sleeping_enabled = options_.sleeping;
    settings.continuous_enabled = options_.continuous;
    scene.physics().set_settings(settings);
    scenario_->build(scene);
    stages_.clear();
    samples_.clear();
    level_ = 0;
    units_ = 0;
    frames_in_stage_ = 0;
    have_last_frame_ = false;
    phase_ = Phase::Running;
}

void BenchmarkApp::run_frame(const AppContext& context, const FrameInfo& frame,
                             double frame_ms) {
    if (frames_in_stage_ == 0) {
        begin_stage(context.scene, frame.frame_index);
    } else if (frames_in_stage_ > scenario_->warmup_frames()) {
        samples_.push_back(frame_ms);
    }
    scenario_->tick(context.scene, frame.frame_index);
    ++frames_in_stage_;
    if (frames_in_stage_ >= options_.stage_frames) {
        finish_stage(context.scene);
        frames_in_stage_ = 0;
        ++level_;
        const bool fixed = scenario_->stage_count() > 0;
        const bool done = fixed ? level_ >= scenario_->stage_count()
                                : !stages_.back().passed ||
                                      level_ >= options_.max_stages ||
                                      units_at_level(*scenario_, level_) >
                                          scenario_->last_units();
        if (done) {
            finish_scenario();
            if (index_ < runs_.size()) {
                phase_ = Phase::Between;
                phase_frames_ = 0;
            } else {
                show_results(context);
            }
            return;
        }
    }
    if (!scenario_->controls_camera()) {
        aim_camera(context.scene, frame.elapsed_seconds);
    }
    update_hud(context.scene, frame_ms);
}

void BenchmarkApp::begin_stage(Scene& scene, std::uint64_t frame_index) {
    const std::uint32_t target = scenario_->stage_count() > 0
                                     ? level_ + 1
                                     : units_at_level(*scenario_, level_);
    scenario_->raise(scene, {units_, target});
    units_ = target;
    samples_.clear();
    StageRecord record{};
    record.level = level_;
    record.units = target;
    record.first_frame = frame_index + scenario_->warmup_frames();
    stages_.push_back(record);
}

void BenchmarkApp::finish_stage(const Scene& scene) {
    StageRecord& record = stages_.back();
    record.frames = options_.stage_frames - scenario_->warmup_frames();
    std::ranges::sort(samples_);
    double total{};
    for (const double sample : samples_) {
        total += sample;
    }
    record.wall_mean_ms = total / static_cast<double>(samples_.size());
    record.wall_p95_ms = samples_[samples_.size() * 95 / 100];
    record.wall_max_ms = samples_.back();
    record.valid = scenario_->acceptable(scene);
    record.passed = record.valid && record.wall_mean_ms <= options_.budget_ms;
    record.checksum = state_checksum(scene);
    record.note = scenario_->verdict(scene);
    solver_lanes_ = scene.physics().stats().solver_lanes;
    std::printf("%-10s level %2u  %7u %-12s  mean %7.2f ms  p95 %7.2f ms  "
                "max %7.2f ms  %s  %s\n",
                std::string{scenario_->name()}.c_str(), record.level,
                record.units, std::string{scenario_->unit()}.c_str(),
                record.wall_mean_ms, record.wall_p95_ms, record.wall_max_ms,
                record.passed ? "ok"
                              : (record.valid ? "over budget" : "failed"),
                record.note.c_str());
    std::fflush(stdout);
}

void BenchmarkApp::finish_scenario() {
    ScenarioResult result{};
    result.name = std::string{scenario_->name()};
    result.threads = runs_[index_].threads;
    result.repeat = runs_[index_].repeat;
    result.display = runs_[index_].display;
    result.window_width = static_cast<std::uint32_t>(run_window_.width);
    result.window_height = static_cast<std::uint32_t>(run_window_.height);
    result.unit = std::string{scenario_->unit()};
    result.stages = stages_;
    for (const StageRecord& stage : stages_) {
        result.score = stage.passed ? stage.units : result.score;
    }
    result.fixed = scenario_->stage_count() > 0;
    result.units = result.fixed
                       ? fixed_units(stages_)
                       : interpolated_units(stages_, options_.budget_ms);
    result.points = points_for(result.name, result.units);
    result.solver_lanes = solver_lanes_;
    results_.push_back(std::move(result));
    ++index_;
}

void BenchmarkApp::show_results(const AppContext& context) {
    show_backdrop(context);
    context.ui.root().clear_children();
    hud_ = nullptr;
    const SuiteOutcome outcome = write_suite_reports(
        settings_, results_, launch_.capture, launch_.headless);
    if (!outcome.message.empty()) {
        std::fprintf(stderr, "%s\n", outcome.message.c_str());
    }
    char settings[160];
    std::snprintf(settings, sizeof settings, "%s  |  budget %.2f ms",
                  effective_mode(settings_) == RunMode::DisplaySweep
                      ? "several displays"
                      : display_label(current_display_).c_str(),
                  options_.budget_ms);
    std::function<void()> again;
    if (launch_.interactive) {
        again = [this] { again_requested_ = true; };
    }
    if (outcome.mode == RunMode::Score) {
        build_results_screen(context.ui, outcome.entries, {settings}, again,
                             [] { request_quit(); });
    } else {
        build_sweep_screen(context.ui, outcome.table, {settings}, again,
                           [] { request_quit(); });
    }
    phase_ = Phase::Results;
}

void BenchmarkApp::aim_camera(Scene& scene, double elapsed_seconds) const {
    const CameraShot shot = scenario_->shot(units_);
    const auto angle =
        static_cast<float>(0.6 * std::sin(0.3 * elapsed_seconds)) + shot.yaw;
    const Vec3 position{shot.target.x + shot.distance * std::sin(angle),
                        shot.target.y + shot.height,
                        shot.target.z + shot.distance * std::cos(angle)};
    scene.camera(scene.current_camera()).look_at_from(position, shot.target);
}

void BenchmarkApp::set_hud(const std::string& text) {
    if (hud_ == nullptr) {
        return;
    }
    hud_->set_text(text);
}

void BenchmarkApp::update_hud(const Scene& scene, double frame_ms) {
    if (hud_ == nullptr) {
        return;
    }
    char text[320];
    std::snprintf(text, sizeof text,
                  "[%zu/%zu] %s   %u threads   %s\nlevel %u   %u %s\n%.2f ms   "
                  "budget %.2f ms\nvoxel bodies %zu   awake %u",
                  index_ + 1, runs_.size(),
                  std::string{scenario_->name()}.c_str(), runs_[index_].threads,
                  display_label(runs_[index_].display).c_str(), level_, units_,
                  std::string{scenario_->unit()}.c_str(), frame_ms,
                  options_.budget_ms, scene.voxel_bodies().size(),
                  scene.physics().stats().awake_bodies);
    hud_->set_text(text);
}

} // namespace voxel::bench
