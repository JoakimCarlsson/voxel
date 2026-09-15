#pragma once

#include <cstdint>
#include <voxel/audio.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct AudioEnvironment {
    AudioReverb reverb{};
    float high_frequency_damping{};
    float ambient_gain{1.0F};

    [[nodiscard]] constexpr bool
    operator==(const AudioEnvironment&) const noexcept = default;
};

[[nodiscard]] AudioEnvironment blend(const AudioEnvironment& from,
                                     const AudioEnvironment& to,
                                     float weight) noexcept;

struct AudioZoneSettings {
    Vec3 half_extents{1.0F, 1.0F, 1.0F};
    std::int32_t priority{};
    bool exclusive{};
    float transition_distance{1.0F};
    float transition_seconds{0.35F};
    AudioEnvironment environment{};
    AudioResourceHandle ambience{};

    [[nodiscard]] constexpr bool
    operator==(const AudioZoneSettings&) const noexcept = default;
};

class AudioZone final {
  public:
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }

    void set_settings(const AudioZoneSettings& settings) noexcept;
    [[nodiscard]] const AudioZoneSettings& settings() const noexcept {
        return settings_;
    }

    [[nodiscard]] float weight_at(Vec3 world_position) const noexcept;

  private:
    bool enabled_{true};
    Transform transform_{};
    AudioZoneSettings settings_{};
};

struct AudioObstructionSettings {
    bool enabled{true};
    std::uint32_t queries_per_frame{8};
    float maximum_distance{60.0F};
    float attack_seconds{0.12F};
    float release_seconds{0.35F};
    float direct_gain{0.35F};
    float low_pass{0.25F};

    [[nodiscard]] constexpr bool
    operator==(const AudioObstructionSettings&) const noexcept = default;
};

struct AudioObstructionQuery {
    AudioSourceHandle source{};
    Vec3 listener{};
    Vec3 position{};
};

} // namespace voxel
