#pragma once

#include <algorithm>
#include <cmath>
#include <voxel/math.hpp>

namespace voxel {

/** Scale and offset that map a cosine angle onto the spot cone ramp. */
struct SpotCone {
    float scale{};
    float offset{1.0F};
};

[[nodiscard]] constexpr float
/**
 * @brief Inverse square falloff multiplied by a smooth window that reaches zero at the light range.
 * @param distance_squared Squared distance to the light.
 * @param inverse_range_squared One over the squared light range.
 */
windowed_inverse_square(float distance_squared,
                        float inverse_range_squared) noexcept {
    const float factor = distance_squared * inverse_range_squared;
    const float window = std::max(1.0F - factor * factor, 0.0F);
    return window * window / std::max(distance_squared, 1e-4F);
}

/** @brief Squared, clamped linear ramp of the cosine angle between the outer
 * and inner cone edges. */
[[nodiscard]] constexpr float spot_cone(float cos_angle,
                                        SpotCone cone) noexcept {
    const float ramp =
        std::clamp(cos_angle * cone.scale + cone.offset, 0.0F, 1.0F);
    return ramp * ramp;
}

/** @brief Builds the cone ramp from the outer angle in degrees and the fraction
 * of it that blends to the inner edge. */
[[nodiscard]] inline SpotCone make_spot_cone(float angle_degrees,
                                             float blend) noexcept {
    const float cos_outer = std::cos(radians(angle_degrees));
    const float cos_inner = std::cos(radians(angle_degrees * (1.0F - blend)));
    SpotCone cone{};
    cone.scale = 1.0F / std::max(cos_inner - cos_outer, 1e-4F);
    cone.offset = -cos_outer * cone.scale;
    return cone;
}

} // namespace voxel
