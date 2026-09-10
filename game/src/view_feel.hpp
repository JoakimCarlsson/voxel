#pragma once

#include <voxel/engine.hpp>

struct SpringTuning {
    float stiffness{};
    float damping{};
};

class Spring final {
  public:
    void kick(float peak, SpringTuning tuning) noexcept;
    void step(float target, SpringTuning tuning, float step_seconds) noexcept;
    void reset() noexcept {
        value_ = 0.0F;
        velocity_ = 0.0F;
    }
    [[nodiscard]] float value() const noexcept {
        return value_;
    }

  private:
    float value_{};
    float velocity_{};
};

struct ViewSample {
    voxel::Vec2 look_radians{};
    float lateral_fraction{};
    float vertical_speed{};
    float speed_fraction{};
    bool on_floor{};
};

class ViewFeel final {
  public:
    void land(float impact_speed) noexcept;
    void jump() noexcept;
    void step(const ViewSample& sample, float delta_seconds) noexcept;
    void reset() noexcept;

    [[nodiscard]] voxel::Vec3 eye_offset() const noexcept;
    [[nodiscard]] float pitch_radians() const noexcept;
    [[nodiscard]] float yaw_radians() const noexcept;
    [[nodiscard]] float roll_radians() const noexcept;
    [[nodiscard]] float fov_offset_degrees() const noexcept;

  private:
    Spring land_{};
    Spring pitch_punch_{};
    Spring sway_pitch_{};
    Spring sway_yaw_{};
    float lean_{};
    float turn_lean_{};
    float fall_pitch_{};
    float fov_offset_{};

    static constexpr float max_step_seconds = 1.0F / 45.0F;

    static constexpr SpringTuning land_tuning{170.0F, 15.0F};
    static constexpr SpringTuning punch_tuning{130.0F, 13.0F};
    static constexpr SpringTuning sway_tuning{90.0F, 14.0F};
    static constexpr float land_meters_per_speed = 0.022F;
    static constexpr float land_max_meters = 0.3F;
    static constexpr float land_pitch_degrees_per_speed = 0.55F;
    static constexpr float land_max_pitch_degrees = 5.5F;
    static constexpr float jump_kick_meters = 0.05F;
    static constexpr float jump_pitch_degrees = 1.4F;

    static constexpr float lean_degrees = 2.6F;
    static constexpr float lean_rate = 9.0F;
    static constexpr float turn_lean_degrees = 2.2F;
    static constexpr float turn_lean_reference = 6.0F;
    static constexpr float turn_lean_rate = 7.0F;

    static constexpr float sway_seconds = 0.055F;
    static constexpr float sway_max_degrees = 2.4F;
    static constexpr float sway_pan_meters_per_radian = 0.09F;

    static constexpr float fall_pitch_degrees_per_speed = 0.22F;
    static constexpr float fall_max_pitch_degrees = 3.2F;
    static constexpr float fall_pitch_rate = 6.0F;

    static constexpr float fov_speed_degrees = 9.0F;
    static constexpr float fov_air_degrees = 2.5F;
    static constexpr float fov_rate = 7.0F;
};
