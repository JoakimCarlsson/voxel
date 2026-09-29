#pragma once

#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

enum class SkyMode : std::uint8_t { LightAndSky, LightOnly, SkyOnly };

class Light {
  public:
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_shadow_enabled(bool enabled) noexcept {
        shadow_enabled_ = enabled;
    }
    [[nodiscard]] bool shadow_enabled() const noexcept {
        return shadow_enabled_;
    }

    void set_color(Color color) noexcept {
        color_ = color;
    }
    [[nodiscard]] Color color() const noexcept {
        return color_;
    }

    void set_energy(float energy) noexcept;
    [[nodiscard]] float energy() const noexcept {
        return energy_;
    }

    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void set_position(Vec3 position) noexcept {
        transform_.origin = position;
    }
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }

    void set_direction(Vec3 world_direction) noexcept;
    void look_at(Vec3 target, Vec3 up = world_up) noexcept;
    void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up) noexcept;
    [[nodiscard]] Vec3 direction() const noexcept {
        return -transform_.basis.z;
    }

  protected:
    Light() = default;
    ~Light() = default;

  private:
    bool enabled_{true};
    bool shadow_enabled_{true};
    Color color_{};
    float energy_{1.0F};
    Transform transform_{};
};

class DirectionalLight final : public Light {
  public:
    void set_angular_size(float degrees) noexcept;
    [[nodiscard]] float angular_size() const noexcept {
        return angular_size_;
    }

    void set_sky_mode(SkyMode mode) noexcept {
        sky_mode_ = mode;
    }
    [[nodiscard]] SkyMode sky_mode() const noexcept {
        return sky_mode_;
    }

    void set_cloud_shadow_enabled(bool enabled) noexcept {
        cloud_shadow_enabled_ = enabled;
    }
    [[nodiscard]] bool cloud_shadow_enabled() const noexcept {
        return cloud_shadow_enabled_;
    }

  private:
    float angular_size_{1.0F};
    SkyMode sky_mode_{SkyMode::LightAndSky};
    bool cloud_shadow_enabled_{true};
};

class PointLight final : public Light {
  public:
    void set_range(float meters) noexcept;
    [[nodiscard]] float range() const noexcept {
        return range_;
    }

    void set_size(float meters) noexcept;
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

  private:
    float range_{5.0F};
    float size_{0.0F};
};

class SpotLight final : public Light {
  public:
    void set_range(float meters) noexcept;
    [[nodiscard]] float range() const noexcept {
        return range_;
    }

    void set_size(float meters) noexcept;
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

    void set_angle(float degrees) noexcept;
    [[nodiscard]] float angle() const noexcept {
        return angle_;
    }

    void set_angle_blend(float blend) noexcept;
    [[nodiscard]] float angle_blend() const noexcept {
        return angle_blend_;
    }

  private:
    float range_{5.0F};
    float size_{0.0F};
    float angle_{45.0F};
    float angle_blend_{1.0F};
};

} // namespace voxel
