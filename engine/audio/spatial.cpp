#include "audio/spatial.hpp"

#include <algorithm>
#include <cmath>
#include <numbers>
#include <optional>

namespace voxel {
namespace {

/**
 * @brief Normalises a vector.
 * @param value Vector to normalise.
 * @return The unit vector, or nullopt when its length is near zero.
 */
[[nodiscard]] std::optional<Vec3> unit(Vec3 value) noexcept {
    const float size = length(value);
    if (size <= 1e-6F) {
        return std::nullopt;
    }
    return value / size;
}

} // namespace

float distance_attenuation(const AudioAttenuation& attenuation,
                           float distance) noexcept {
    const float minimum = std::max(attenuation.minimum_distance, 0.001F);
    const float maximum = std::max(attenuation.maximum_distance, minimum);
    if (distance <= minimum) {
        return 1.0F;
    }
    if (distance >= maximum) {
        return attenuation.rolloff == AudioRolloff::None ? 1.0F : 0.0F;
    }
    switch (attenuation.rolloff) {
    case AudioRolloff::None:
        return 1.0F;
    case AudioRolloff::Linear:
        return std::clamp((maximum - distance) / (maximum - minimum), 0.0F,
                          1.0F);
    case AudioRolloff::InverseDistance:
        break;
    }
    const float inverse = minimum / distance;
    const float edge = minimum / maximum;
    return std::clamp((inverse - edge) / (1.0F - edge), 0.0F, 1.0F);
}

float cone_attenuation(const AudioCone& cone, const ConeAim& aim) noexcept {
    if (!cone.directional()) {
        return 1.0F;
    }
    const Vec3 forward =
        unit(aim.source_forward).value_or(Vec3{0.0F, 0.0F, -1.0F});
    const Vec3 direction = unit(aim.to_listener).value_or(forward);
    const float cosine = std::clamp(dot(forward, direction), -1.0F, 1.0F);
    const float angle = degrees(std::acos(cosine)) * 2.0F;
    const float inner = std::clamp(cone.inner_degrees, 0.0F, 360.0F);
    const float outer = std::clamp(cone.outer_degrees, inner, 360.0F);
    if (angle <= inner) {
        return 1.0F;
    }
    const float outer_gain = std::clamp(cone.outer_gain, 0.0F, 1.0F);
    if (angle >= outer) {
        return outer_gain;
    }
    const float blend = (angle - inner) / std::max(outer - inner, 1e-4F);
    return 1.0F + ((outer_gain - 1.0F) * blend);
}

float doppler_rate(const SpatialInput& input, float distance) noexcept {
    if (!input.doppler || distance <= 1e-4F) {
        return 1.0F;
    }
    const Vec3 direction =
        (input.source_position - input.listener_position) / distance;
    const float scale = std::clamp(input.doppler_scale, 0.0F, 10.0F);
    const float listener = dot(input.listener_velocity, direction) * scale;
    const float source = dot(input.source_velocity, direction) * scale;
    const float numerator = audio_speed_of_sound + listener;
    const float denominator = audio_speed_of_sound + source;
    if (denominator <= 1.0F || numerator <= 0.0F) {
        return 1.0F;
    }
    return std::clamp(numerator / denominator, 0.25F, 4.0F);
}

SpatialResult spatialize(const SpatialInput& input) noexcept {
    SpatialResult result;
    const Vec3 offset = input.source_position - input.listener_position;
    result.distance = length(offset);
    const float attenuation =
        distance_attenuation(input.attenuation, result.distance);
    const float cone =
        cone_attenuation(input.cone, ConeAim{input.source_forward, -offset});
    result.gain = attenuation * cone;
    result.rate = doppler_rate(input, result.distance);

    const Vec3 right =
        unit(input.listener_right).value_or(Vec3{1.0F, 0.0F, 0.0F});
    const Vec3 direction = unit(offset).value_or(Vec3{});
    const float lateral = result.distance <= 1e-4F
                              ? 0.0F
                              : std::clamp(dot(direction, right), -1.0F, 1.0F);
    const Vec3 forward =
        unit(input.listener_forward).value_or(Vec3{0.0F, 0.0F, -1.0F});
    const float behind = std::clamp(dot(direction, forward), -1.0F, 1.0F);
    const float rear = behind < 0.0F ? 1.0F + (behind * 0.25F) : 1.0F;

    const float pan = (lateral + 1.0F) * 0.5F;
    const float angle = pan * (std::numbers::pi_v<float> * 0.5F);
    result.gain_left = std::cos(angle) * result.gain * rear;
    result.gain_right = std::sin(angle) * result.gain * rear;
    return result;
}

} // namespace voxel
