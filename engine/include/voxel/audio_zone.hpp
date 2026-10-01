#pragma once

#include <cstdint>
#include <voxel/audio.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief Reverb and damping applied while a listener is in a zone. */
struct AudioEnvironment {
    AudioReverb reverb{};
    float high_frequency_damping{};
    float ambient_gain{1.0F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioEnvironment&) const noexcept = default;
};

/**
 * @brief Interpolates between two environments.
 * @param from Environment at weight 0.
 * @param to Environment at weight 1.
 * @param weight Blend weight.
 * @return The blended environment.
 */
[[nodiscard]] AudioEnvironment blend(const AudioEnvironment& from,
                                     const AudioEnvironment& to,
                                     float weight) noexcept;

/** @brief Shape, priority and environment of a zone. */
struct AudioZoneSettings {
    Vec3 half_extents{1.0F, 1.0F, 1.0F};
    std::int32_t priority{};
    bool exclusive{};
    float transition_distance{1.0F};
    float transition_seconds{0.35F};
    AudioEnvironment environment{};
    AudioResourceHandle ambience{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioZoneSettings&) const noexcept = default;
};

/** @brief A box region that changes the audio environment. */
class AudioZone final {
  public:
    /**
     * @brief Enables or disables the zone.
     * @param enabled True to enable.
     */
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    /**
     * @brief Tells whether the zone is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    /**
     * @brief Sets the zone transform.
     * @param transform World transform.
     */
    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    /**
     * @brief Returns the zone transform.
     * @return World transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }

    /**
     * @brief Sets the zone settings, keeping them valid.
     * @param settings New settings.
     */
    void set_settings(const AudioZoneSettings& settings) noexcept;
    /**
     * @brief Returns the zone settings.
     * @return The settings.
     */
    [[nodiscard]] const AudioZoneSettings& settings() const noexcept {
        return settings_;
    }

    /**
     * @brief Computes how strongly the zone applies at a point.
     * @param world_position Point in world space.
     * @return Weight from 0 outside to 1 deep inside, fading over the
     * transition distance.
     */
    [[nodiscard]] float weight_at(Vec3 world_position) const noexcept;

  private:
    bool enabled_{true};
    Transform transform_{};
    AudioZoneSettings settings_{};
};

/** @brief Settings for source obstruction queries. */
struct AudioObstructionSettings {
    bool enabled{true};
    std::uint32_t queries_per_frame{8};
    float maximum_distance{60.0F};
    float attack_seconds{0.12F};
    float release_seconds{0.35F};
    float direct_gain{0.35F};
    float low_pass{0.25F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioObstructionSettings&) const noexcept = default;
};

/** @brief A line of sight query between a listener and a source. */
struct AudioObstructionQuery {
    AudioSourceHandle source{};
    Vec3 listener{};
    Vec3 position{};
};

} // namespace voxel
