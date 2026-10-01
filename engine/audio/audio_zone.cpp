#include <algorithm>
#include <cmath>
#include <voxel/audio_zone.hpp>

namespace voxel {
namespace {

/**
 * @brief Length of a basis axis, used to undo its scale.
 * @param axis Basis axis vector.
 * @return The axis length, or 1 when it is near zero.
 */
[[nodiscard]] float axis_extent(Vec3 axis) noexcept {
    const float size = length(axis);
    return size <= 1e-6F ? 1.0F : size;
}

} // namespace

AudioEnvironment blend(const AudioEnvironment& from, const AudioEnvironment& to,
                       float weight) noexcept {
    const float t = std::clamp(weight, 0.0F, 1.0F);
    AudioEnvironment result;
    result.reverb.send =
        from.reverb.send + ((to.reverb.send - from.reverb.send) * t);
    result.reverb.decay_seconds =
        from.reverb.decay_seconds +
        ((to.reverb.decay_seconds - from.reverb.decay_seconds) * t);
    result.reverb.damping =
        from.reverb.damping + ((to.reverb.damping - from.reverb.damping) * t);
    result.high_frequency_damping =
        from.high_frequency_damping +
        ((to.high_frequency_damping - from.high_frequency_damping) * t);
    result.ambient_gain =
        from.ambient_gain + ((to.ambient_gain - from.ambient_gain) * t);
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
    if (!enabled_) {
        return 0.0F;
    }
    const Vec3 offset = world_position - transform_.origin;
    const Basis& basis = transform_.basis;
    const Vec3 local{dot(offset, basis.x) / axis_extent(basis.x),
                     dot(offset, basis.y) / axis_extent(basis.y),
                     dot(offset, basis.z) / axis_extent(basis.z)};
    const Vec3 half = settings_.half_extents;
    const Vec3 delta{std::fabs(local.x) - half.x, std::fabs(local.y) - half.y,
                     std::fabs(local.z) - half.z};
    const Vec3 outside{std::max(delta.x, 0.0F), std::max(delta.y, 0.0F),
                       std::max(delta.z, 0.0F)};
    const float exterior = length(outside);
    const float interior =
        std::min(std::max(delta.x, std::max(delta.y, delta.z)), 0.0F);
    const float signed_distance = exterior + interior;
    const float span = settings_.transition_distance * 2.0F;
    return std::clamp(0.5F - (signed_distance / span), 0.0F, 1.0F);
}

} // namespace voxel
