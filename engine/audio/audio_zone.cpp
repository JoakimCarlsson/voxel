#include "audio/audio_bridge.hpp"

#include <algorithm>
#include <voxel/audio_zone.hpp>

namespace voxel {
namespace {

/**
 * @brief Converts an environment to the bridge layout.
 * @param environment Environment to convert.
 * @return The bridge environment.
 */
[[nodiscard]] VoxelAudioEnvironment
to_bridge(const AudioEnvironment& environment) noexcept {
    return VoxelAudioEnvironment{
        environment.reverb.send, environment.reverb.decay_seconds,
        environment.reverb.damping, environment.high_frequency_damping,
        environment.ambient_gain};
}

} // namespace

AudioEnvironment blend(const AudioEnvironment& from, const AudioEnvironment& to,
                       float weight) noexcept {
    const VoxelAudioEnvironment source = to_bridge(from);
    const VoxelAudioEnvironment target = to_bridge(to);
    VoxelAudioEnvironment mixed{};
    voxel_audio_blend(&source, &target, weight, &mixed);
    AudioEnvironment result;
    result.reverb.send = mixed.reverb_send;
    result.reverb.decay_seconds = mixed.reverb_decay_seconds;
    result.reverb.damping = mixed.reverb_damping;
    result.high_frequency_damping = mixed.high_frequency_damping;
    result.ambient_gain = mixed.ambient_gain;
    return result;
}

void AudioZone::set_settings(const AudioZoneSettings& settings) noexcept {
    settings_ = settings;
    settings_.half_extents.x = std::max(settings_.half_extents.x, 0.0F);
    settings_.half_extents.y = std::max(settings_.half_extents.y, 0.0F);
    settings_.half_extents.z = std::max(settings_.half_extents.z, 0.0F);
    settings_.transition_distance =
        std::max(settings_.transition_distance, 0.001F);
    settings_.transition_seconds = std::max(settings_.transition_seconds, 0.0F);
}

float AudioZone::weight_at(Vec3 world_position) const noexcept {
    VoxelAudioZone zone{};
    zone.enabled = enabled_ ? 1U : 0U;
    const Basis& basis = transform_.basis;
    const Vec3 columns[3] = {basis.x, basis.y, basis.z};
    for (std::size_t column = 0; column < 3; ++column) {
        zone.basis[column][0] = columns[column].x;
        zone.basis[column][1] = columns[column].y;
        zone.basis[column][2] = columns[column].z;
    }
    zone.origin[0] = transform_.origin.x;
    zone.origin[1] = transform_.origin.y;
    zone.origin[2] = transform_.origin.z;
    zone.half_extents[0] = settings_.half_extents.x;
    zone.half_extents[1] = settings_.half_extents.y;
    zone.half_extents[2] = settings_.half_extents.z;
    zone.transition_distance = settings_.transition_distance;
    const float position[3] = {world_position.x, world_position.y,
                               world_position.z};
    return voxel_audio_zone_weight(&zone, &position);
}

} // namespace voxel
