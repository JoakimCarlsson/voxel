#pragma once

#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/scene_native.hpp>

namespace voxel {

/**
 * Whether a directional light contributes light, a sky disc, or both.
 */
enum class SkyMode : std::uint8_t { LightAndSky, LightOnly, SkyOnly };

/**
 * Shared state of all lights: enabled flags, colour, energy and transform.
 */
class Light {
  public:
    /**
     * @brief Enables or disables the light.
     * @param enabled New state.
     */
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    /**
     * @brief Reports whether the light is enabled.
     */
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    /**
     * @brief Enables or disables shadow casting.
     * @param enabled New state.
     */
    void set_shadow_enabled(bool enabled) noexcept {
        shadow_enabled_ = enabled;
    }
    /**
     * @brief Reports whether the light casts shadows.
     */
    [[nodiscard]] bool shadow_enabled() const noexcept {
        return shadow_enabled_;
    }

    /**
     * @brief Sets the light colour.
     * @param color New colour.
     */
    void set_color(Color color) noexcept {
        color_ = color;
    }
    /**
     * @brief Returns the light colour.
     */
    [[nodiscard]] Color color() const noexcept {
        return color_;
    }

    /**
     * @brief Sets the light energy, clamped to be non-negative.
     * @param energy New energy.
     */
    void set_energy(float energy) noexcept {
        energy_ = voxel_light_clamp(0U, energy);
    }
    /**
     * @brief Returns the light energy.
     */
    [[nodiscard]] float energy() const noexcept {
        return energy_;
    }

    /**
     * @brief Sets the full light transform.
     * @param transform New transform.
     */
    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    /**
     * @brief Returns the light transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /**
     * @brief Moves the light, keeping its orientation.
     * @param position New world position.
     */
    void set_position(Vec3 position) noexcept {
        transform_.origin = position;
    }
    /**
     * @brief Returns the world position.
     */
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }

    /**
     * @brief Orients the light to face a direction, keeping its position.
     * @param world_direction World-space direction to face; need not be
     * normalized.
     */
    void set_direction(Vec3 world_direction) noexcept {
        voxel_light_facing(transform_.origin, world_direction,
                           &transform_.basis);
    }
    /**
     * @brief Orients the light at its current position toward a target.
     * @param target World-space point to face.
     * @param up Up reference.
     */
    void look_at(Vec3 target, Vec3 up = world_up) noexcept {
        voxel_looking_at(transform_.origin, target, up, &transform_);
    }
    /**
     * @brief Places the light and orients it toward a target.
     * @param position New world position.
     * @param target World-space point to face.
     * @param up Up reference.
     */
    void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up) noexcept {
        voxel_looking_at(position, target, up, &transform_);
    }
    /**
     * @brief Returns the world-space facing direction (the negative basis z
     * axis).
     */
    [[nodiscard]] Vec3 direction() const noexcept {
        return -transform_.basis.z;
    }

  protected:
    /**
     * @brief Constructs a light with default state; only derived lights are
     * creatable.
     */
    Light() = default;
    /**
     * @brief Destroys the light; not virtual, so lights are not deleted through
     * the base.
     */
    ~Light() = default;

  private:
    bool enabled_{true};
    bool shadow_enabled_{true};
    Color color_{};
    float energy_{1.0F};
    Transform transform_{};
};

/**
 * A light at infinity with an angular size, such as the sun.
 */
class DirectionalLight final : public Light {
  public:
    /**
     * @brief Sets the angular diameter, clamped to the supported range.
     * @param degrees Size in degrees.
     */
    void set_angular_size(float degrees) noexcept {
        angular_size_ = voxel_light_clamp(1U, degrees);
    }
    /**
     * @brief Returns the angular diameter in degrees.
     */
    [[nodiscard]] float angular_size() const noexcept {
        return angular_size_;
    }

    /**
     * @brief Sets whether the light acts as light, sky disc, or both.
     * @param mode New mode.
     */
    void set_sky_mode(SkyMode mode) noexcept {
        sky_mode_ = mode;
    }
    /**
     * @brief Returns the sky mode.
     */
    [[nodiscard]] SkyMode sky_mode() const noexcept {
        return sky_mode_;
    }

    /**
     * @brief Enables or disables cloud shadows cast by this light.
     * @param enabled New state.
     */
    void set_cloud_shadow_enabled(bool enabled) noexcept {
        cloud_shadow_enabled_ = enabled;
    }
    /**
     * @brief Reports whether cloud shadows are enabled.
     */
    [[nodiscard]] bool cloud_shadow_enabled() const noexcept {
        return cloud_shadow_enabled_;
    }

  private:
    float angular_size_{1.0F};
    SkyMode sky_mode_{SkyMode::LightAndSky};
    bool cloud_shadow_enabled_{true};
};

/**
 * An omnidirectional light with a range and radius.
 */
class PointLight final : public Light {
  public:
    /**
     * @brief Sets the reach of the light, clamped to the supported range.
     * @param meters Range in meters.
     */
    void set_range(float meters) noexcept {
        range_ = voxel_light_clamp(2U, meters);
    }
    /**
     * @brief Returns the range in meters.
     */
    [[nodiscard]] float range() const noexcept {
        return range_;
    }

    /**
     * @brief Sets the emitter radius for soft shadows, clamped to the supported
     * range.
     * @param meters Size in meters.
     */
    void set_size(float meters) noexcept {
        size_ = voxel_light_clamp(3U, meters);
    }
    /**
     * @brief Returns the emitter size in meters.
     */
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

  private:
    float range_{5.0F};
    float size_{0.0F};
};

/**
 * A cone light with a range, radius and cone angle.
 */
class SpotLight final : public Light {
  public:
    /**
     * @brief Sets the reach of the light, clamped to the supported range.
     * @param meters Range in meters.
     */
    void set_range(float meters) noexcept {
        range_ = voxel_light_clamp(2U, meters);
    }
    /**
     * @brief Returns the range in meters.
     */
    [[nodiscard]] float range() const noexcept {
        return range_;
    }

    /**
     * @brief Sets the emitter radius for soft shadows, clamped to the supported
     * range.
     * @param meters Size in meters.
     */
    void set_size(float meters) noexcept {
        size_ = voxel_light_clamp(3U, meters);
    }
    /**
     * @brief Returns the emitter size in meters.
     */
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

    /**
     * @brief Sets the cone angle, clamped to the supported range.
     * @param degrees Angle in degrees.
     */
    void set_angle(float degrees) noexcept {
        angle_ = voxel_light_clamp(4U, degrees);
    }
    /**
     * @brief Returns the cone angle in degrees.
     */
    [[nodiscard]] float angle() const noexcept {
        return angle_;
    }

    /**
     * @brief Sets the cone edge softness, clamped to [0, 1].
     * @param blend Blend factor.
     */
    void set_angle_blend(float blend) noexcept {
        angle_blend_ = voxel_light_clamp(5U, blend);
    }
    /**
     * @brief Returns the cone edge softness.
     */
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
