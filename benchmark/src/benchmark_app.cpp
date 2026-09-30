#include "benchmark_app.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <voxel/ui_container.hpp>

namespace voxel::bench {

std::uint32_t units_at_level(std::uint32_t first, std::uint32_t level) {
    const double scale = std::pow(2.0, static_cast<double>(level) / 2.0);
    return static_cast<std::uint32_t>(std::lround(first * scale));
}

BenchmarkApp::BenchmarkApp(Scenario& scenario, BenchmarkOptions options)
    : scenario_{scenario}, options_{options} {}

void BenchmarkApp::start(const AppContext& context) {
    PhysicsSettings settings = context.scene.physics().settings();
    settings.worker_threads = options_.threads;
    settings.simd_lanes = options_.lanes;
    settings.sleeping_enabled = options_.sleeping;
    settings.continuous_enabled = options_.continuous;
    context.scene.physics().set_settings(settings);
    scenario_.build(context.scene);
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
    if (finished_) {
        return;
    }
    if (frames_in_stage_ == 0) {
        begin_stage(context.scene, frame.frame_index);
    } else if (frames_in_stage_ > spawn_frames) {
        samples_.push_back(frame_ms);
    }
    scenario_.tick(context.scene, frame.frame_index);
    ++frames_in_stage_;
    if (frames_in_stage_ >= options_.stage_frames) {
        finish_stage(context.scene);
        frames_in_stage_ = 0;
        ++level_;
        finished_ = !stages_.back().passed || level_ >= options_.max_stages ||
                    units_at_level(scenario_.first_units(), level_) >
                        scenario_.last_units();
    }
    aim_camera(context.scene, frame.elapsed_seconds);
    update_hud(context.scene, frame_ms);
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

const std::vector<StageRecord>& BenchmarkApp::stages() const noexcept {
    return stages_;
}

std::uint32_t BenchmarkApp::score() const noexcept {
    std::uint32_t result{};
    for (const StageRecord& stage : stages_) {
        if (stage.passed) {
            result = stage.units;
        }
    }
    return result;
}

void BenchmarkApp::begin_stage(Scene& scene, std::uint64_t frame_index) {
    const std::uint32_t target =
        units_at_level(scenario_.first_units(), level_);
    scenario_.raise(scene, {units_, target});
    units_ = target;
    samples_.clear();
    StageRecord record{};
    record.level = level_;
    record.units = target;
    record.first_frame = frame_index + spawn_frames;
    stages_.push_back(record);
}

namespace {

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

std::uint32_t BenchmarkApp::solver_lanes() const noexcept {
    return solver_lanes_;
}

void BenchmarkApp::finish_stage(const Scene& scene) {
    StageRecord& record = stages_.back();
    record.frames = options_.stage_frames - spawn_frames;
    std::ranges::sort(samples_);
    double total{};
    for (const double sample : samples_) {
        total += sample;
    }
    record.wall_mean_ms = total / static_cast<double>(samples_.size());
    record.wall_p95_ms = samples_[samples_.size() * 95 / 100];
    record.wall_max_ms = samples_.back();
    record.passed = record.wall_mean_ms <= options_.budget_ms;
    record.checksum = state_checksum(scene);
    record.note = scenario_.verdict(scene);
    solver_lanes_ = scene.physics().stats().solver_lanes;
    std::printf("%-10s level %2u  %7u %-12s  mean %7.2f ms  p95 %7.2f ms  "
                "max %7.2f ms  %s  %s\n",
                std::string{scenario_.name()}.c_str(), record.level,
                record.units, std::string{scenario_.unit()}.c_str(),
                record.wall_mean_ms, record.wall_p95_ms, record.wall_max_ms,
                record.passed ? "ok" : "over budget", record.note.c_str());
    std::fflush(stdout);
}

void BenchmarkApp::aim_camera(Scene& scene, double elapsed_seconds) const {
    const CameraShot shot = scenario_.shot(units_);
    const auto angle =
        static_cast<float>(0.6 * std::sin(0.3 * elapsed_seconds));
    const Vec3 position{shot.target.x + shot.distance * std::sin(angle),
                        shot.target.y + shot.height,
                        shot.target.z + shot.distance * std::cos(angle)};
    scene.camera(scene.current_camera()).look_at_from(position, shot.target);
}

void BenchmarkApp::update_hud(const Scene& scene, double frame_ms) {
    char text[256];
    std::snprintf(text, sizeof text,
                  "%s  level %u  %u %s\n%.2f ms  (budget %.2f ms)\nvoxel "
                  "bodies %zu  awake %u",
                  std::string{scenario_.name()}.c_str(), level_, units_,
                  std::string{scenario_.unit()}.c_str(), frame_ms,
                  options_.budget_ms, scene.voxel_bodies().size(),
                  scene.physics().stats().awake_bodies);
    hud_->set_text(text);
}

} // namespace voxel::bench
