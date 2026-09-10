#include "view_feel.hpp"

#include <algorithm>
#include <cmath>

namespace {

[[nodiscard]] float approach(float current, float target, float rate,
                             float step_seconds) noexcept {
    return current +
           (target - current) *
               (1.0F - std::exp(-rate * std::max(step_seconds, 0.0F)));
}

} // namespace

void Spring::kick(float peak, SpringTuning tuning) noexcept {
    velocity_ += peak * std::sqrt(tuning.stiffness);
}

void Spring::step(float target, SpringTuning tuning,
                  float step_seconds) noexcept {
    velocity_ +=
        (tuning.stiffness * (target - value_) - tuning.damping * velocity_) *
        step_seconds;
    value_ += velocity_ * step_seconds;
}

void ViewFeel::reset() noexcept {
    land_.reset();
    pitch_punch_.reset();
    sway_pitch_.reset();
    sway_yaw_.reset();
    lean_ = 0.0F;
    turn_lean_ = 0.0F;
    fall_pitch_ = 0.0F;
    fov_offset_ = 0.0F;
}

void ViewFeel::land(float impact_speed) noexcept {
    const float drop =
        std::min(impact_speed * land_meters_per_speed, land_max_meters);
    land_.kick(-drop, land_tuning);
    const float punch = std::min(impact_speed * land_pitch_degrees_per_speed,
                                 land_max_pitch_degrees);
    pitch_punch_.kick(-voxel::radians(punch), punch_tuning);
}

void ViewFeel::jump() noexcept {
    land_.kick(jump_kick_meters, land_tuning);
    pitch_punch_.kick(voxel::radians(jump_pitch_degrees), punch_tuning);
}

void ViewFeel::step(const ViewSample& sample, float delta_seconds) noexcept {
    const float step_seconds =
        std::clamp(delta_seconds, 0.0F, max_step_seconds);

    const float lean_target =
        -std::clamp(sample.lateral_fraction, -1.0F, 1.0F) *
        voxel::radians(lean_degrees) * (sample.on_floor ? 1.0F : 0.45F);
    lean_ = approach(lean_, lean_target, lean_rate, step_seconds);

    const float turn_rate =
        step_seconds > 0.0F ? sample.look_radians.x / step_seconds : 0.0F;
    const float turn_target =
        std::clamp(turn_rate / turn_lean_reference, -1.0F, 1.0F) *
        voxel::radians(turn_lean_degrees);
    turn_lean_ =
        approach(turn_lean_, turn_target, turn_lean_rate, step_seconds);

    const float sway_limit = voxel::radians(sway_max_degrees);
    const float yaw_lag =
        std::clamp(-turn_rate * sway_seconds, -sway_limit, sway_limit);
    const float pitch_rate =
        step_seconds > 0.0F ? sample.look_radians.y / step_seconds : 0.0F;
    const float pitch_lag =
        std::clamp(-pitch_rate * sway_seconds, -sway_limit, sway_limit);
    const float fall_target =
        sample.on_floor
            ? 0.0F
            : std::clamp(sample.vertical_speed * fall_pitch_degrees_per_speed,
                         -fall_max_pitch_degrees, fall_max_pitch_degrees);
    fall_pitch_ = approach(fall_pitch_, voxel::radians(fall_target),
                           fall_pitch_rate, step_seconds);

    const float fov_target =
        std::clamp(sample.speed_fraction, 0.0F, 1.5F) * fov_speed_degrees +
        (sample.on_floor ? 0.0F : fov_air_degrees);
    fov_offset_ = approach(fov_offset_, fov_target, fov_rate, step_seconds);

    land_.step(0.0F, land_tuning, step_seconds);
    pitch_punch_.step(0.0F, punch_tuning, step_seconds);
    sway_yaw_.step(yaw_lag, sway_tuning, step_seconds);
    sway_pitch_.step(pitch_lag, sway_tuning, step_seconds);
}

voxel::Vec3 ViewFeel::eye_offset() const noexcept {
    return voxel::Vec3{sway_yaw_.value() * sway_pan_meters_per_radian,
                       land_.value(), 0.0F};
}

float ViewFeel::pitch_radians() const noexcept {
    return pitch_punch_.value() + sway_pitch_.value() + fall_pitch_;
}

float ViewFeel::yaw_radians() const noexcept {
    return sway_yaw_.value();
}

float ViewFeel::roll_radians() const noexcept {
    return lean_ + turn_lean_;
}

float ViewFeel::fov_offset_degrees() const noexcept {
    return fov_offset_;
}
