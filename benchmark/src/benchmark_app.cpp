#include "benchmark_app.hpp"

#include "results_screen.hpp"
#include "scenarios/staging.hpp"
#include "scenes.hpp"
#include "scoring.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <voxel/desktop.hpp>
#include <voxel/ui_container.hpp>

namespace voxel::bench {

namespace {

constexpr std::uint64_t intro_frames = 45;
constexpr std::uint64_t between_frames = 60;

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

BenchmarkApp::BenchmarkApp(std::vector<RunSpec> runs, BenchmarkOptions options,
                           bool interactive, bool sweep)
    : runs_{std::move(runs)}, options_{options}, interactive_{interactive},
      sweep_{sweep} {}

void BenchmarkApp::start(const AppContext& context) {
    add_camera_and_sun(context.scene);
    auto& margin = context.ui.add<ui::MarginContainer>();
    margin.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    margin.add_constant_override("margin_left", 16.0F);
    margin.add_constant_override("margin_top", 16.0F);
    hud_ = &margin.add<ui::Label>();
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
    case Phase::Intro:
        set_hud("VOXEL BENCHMARK\n" + std::to_string(runs_.size()) +
                " scenarios");
        if (++phase_frames_ >= intro_frames) {
            begin_scenario(context);
        }
        break;
    case Phase::Running:
        run_frame(context, frame, frame_ms);
        break;
    case Phase::Between:
        set_hud("Next: " + runs_[index_].scenario +
                (sweep_
                     ? "  " + std::to_string(runs_[index_].threads) + " threads"
                     : std::string{}));
        if (++phase_frames_ >= between_frames) {
            begin_scenario(context);
        }
        break;
    case Phase::Results:
        finished_ = !interactive_;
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

const std::vector<ScenarioResult>& BenchmarkApp::results() const noexcept {
    return results_;
}

bool BenchmarkApp::completed() const noexcept {
    return phase_ == Phase::Results;
}

void BenchmarkApp::begin_scenario(const AppContext& context) {
    Scene& scene = context.scene;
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
        const bool done =
            !stages_.back().passed || level_ >= options_.max_stages ||
            units_at_level(*scenario_, level_) > scenario_->last_units();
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
    const std::uint32_t target = units_at_level(*scenario_, level_);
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
    result.unit = std::string{scenario_->unit()};
    result.stages = stages_;
    for (const StageRecord& stage : stages_) {
        result.score = stage.passed ? stage.units : result.score;
    }
    result.units = interpolated_units(stages_, options_.budget_ms);
    result.points = points_for(result.name, result.units);
    result.solver_lanes = solver_lanes_;
    results_.push_back(std::move(result));
    ++index_;
}

void BenchmarkApp::show_results(const AppContext& context) {
    Scene& scene = context.scene;
    clear_scene(scene);
    static_cast<void>(add_camera_and_sun(scene));
    scene.environment().set_background_mode(BackgroundMode::Sky);
    scene.camera(scene.current_camera())
        .look_at_from({0.0F, 12.0F, 40.0F}, {0.0F, 12.0F, 0.0F});
    hud_->set_text("");
    char settings[128];
    std::snprintf(settings, sizeof settings, "%.0f x %.0f  |  budget %.2f ms",
                  context.ui.root().size().x, context.ui.root().size().y,
                  options_.budget_ms);
    if (sweep_) {
        build_sweep_screen(context.ui, sweep_rows(results_), {settings},
                           [] { request_quit(); });
        phase_ = Phase::Results;
        return;
    }
    std::vector<ScoreEntry> entries;
    entries.reserve(results_.size());
    for (const ScenarioResult& result : results_) {
        entries.push_back({result.name, result.units, result.points});
    }
    build_results_screen(context.ui, entries, {settings},
                         [] { request_quit(); });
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
    hud_->set_text(text);
}

void BenchmarkApp::update_hud(const Scene& scene, double frame_ms) {
    char text[320];
    std::snprintf(text, sizeof text,
                  "[%zu/%zu] %s   %u threads\nlevel %u   %u %s\n%.2f ms   "
                  "budget %.2f ms\nvoxel bodies %zu   awake %u",
                  index_ + 1, runs_.size(),
                  std::string{scenario_->name()}.c_str(), runs_[index_].threads,
                  level_, units_, std::string{scenario_->unit()}.c_str(),
                  frame_ms, options_.budget_ms, scene.voxel_bodies().size(),
                  scene.physics().stats().awake_bodies);
    hud_->set_text(text);
}

} // namespace voxel::bench
