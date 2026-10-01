#pragma once

#include <voxel/audio.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** Listener, source and shaping state that spatialize reads. */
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

/** Per-channel and overall gain, playback rate and distance from spatialize. */
struct SpatialResult {
    float gain_left{1.0F};
    float gain_right{1.0F};
    float gain{1.0F};
    float rate{1.0F};
    float distance{};
};

/**
 * @brief Gain from distance under an attenuation model.
 * @param attenuation Minimum and maximum distance and rolloff curve.
 * @param distance Source to listener distance.
 * @return Gain in [0, 1]; 1 inside the minimum distance.
 */
[[nodiscard]] float distance_attenuation(const AudioAttenuation& attenuation,
                                         float distance) noexcept;
/** Source facing and the direction from the source to the listener. */
struct ConeAim {
    Vec3 source_forward{0.0F, 0.0F, -1.0F};
    Vec3 to_listener{0.0F, 0.0F, -1.0F};
};

/**
 * @brief Gain from the source's directional cone.
 * @param cone Inner and outer angles and outer gain.
 * @param aim Source facing and direction to the listener.
 * @return 1 for a non-directional cone, else a gain between 1 and the outer
 * gain.
 */
[[nodiscard]] float cone_attenuation(const AudioCone& cone,
                                     const ConeAim& aim) noexcept;
/**
 * @brief Playback rate ratio from listener and source motion.
 * @param input Positions, velocities and Doppler settings.
 * @param distance Source to listener distance.
 * @return Rate clamped to [0.25, 4]; 1 when Doppler is off or the distance is
 * negligible.
 */
[[nodiscard]] float doppler_rate(const SpatialInput& input,
                                 float distance) noexcept;
/**
 * @brief Combines attenuation, cone, Doppler and stereo panning.
 * @param input Listener and source state.
 * @return Left and right gains, overall gain, rate and distance.
 */
[[nodiscard]] SpatialResult spatialize(const SpatialInput& input) noexcept;

/** Speed of sound in metres per second used for Doppler. */
inline constexpr float audio_speed_of_sound = 343.0F;

} // namespace voxel
