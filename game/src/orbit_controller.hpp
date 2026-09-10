#pragma once

#include <voxel/engine.hpp>

class OrbitController final {
  public:
    void set_target(voxel::Vec3 target) noexcept;
    [[nodiscard]] voxel::Vec3 target() const noexcept {
        return target_;
    }
    [[nodiscard]] voxel::Vec3 position() const noexcept;

    void add_orbit(voxel::Vec2 delta) noexcept;
    void add_pan(voxel::Vec2 delta, const voxel::Camera& camera) noexcept;
    void add_zoom(float wheel) noexcept;
    void update(const voxel::Camera& camera);
    void apply_to_camera(voxel::Camera& camera) const;

    static constexpr float base_fov_degrees = 60.0F;

  private:
    voxel::Vec3 target_{0.0F, 0.4F, 0.0F};
    float yaw_{0.706F};
    float pitch_{0.493F};
    float distance_{10.12F};

    static constexpr float radians_per_pixel = 0.005F;
    static constexpr float pan_meters_per_pixel = 0.0015F;
    static constexpr float zoom_rate = 0.12F;
    static constexpr float min_pitch = -1.45F;
    static constexpr float max_pitch = 1.45F;
    static constexpr float min_distance = 1.0F;
    static constexpr float max_distance = 40.0F;
};
