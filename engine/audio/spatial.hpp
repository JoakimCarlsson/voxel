#pragma once

#include <voxel/audio.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct SpatialInput {
    Vec3 listener_position{};
    Vec3 listener_forward{0.0F, 0.0F, -1.0F};
    Vec3 listener_up{0.0F, 1.0F, 0.0F};
    Vec3 listener_right{1.0F, 0.0F, 0.0F};
    Vec3 listener_velocity{};
    Vec3 source_position{};
    Vec3 source_forward{0.0F, 0.0F, -1.0F};
    Vec3 source_velocity{};
    AudioAttenuation attenuation{};
    AudioCone cone{};
    bool doppler{};
    float doppler_scale{1.0F};
};

struct SpatialResult {
    float gain_left{1.0F};
    float gain_right{1.0F};
    float gain{1.0F};
    float rate{1.0F};
    float distance{};
};

[[nodiscard]] float distance_attenuation(const AudioAttenuation& attenuation,
                                         float distance) noexcept;
struct ConeAim {
    Vec3 source_forward{0.0F, 0.0F, -1.0F};
    Vec3 to_listener{0.0F, 0.0F, -1.0F};
};

[[nodiscard]] float cone_attenuation(const AudioCone& cone,
                                     const ConeAim& aim) noexcept;
[[nodiscard]] float doppler_rate(const SpatialInput& input,
                                 float distance) noexcept;
[[nodiscard]] SpatialResult spatialize(const SpatialInput& input) noexcept;

inline constexpr float audio_speed_of_sound = 343.0F;

} // namespace voxel
