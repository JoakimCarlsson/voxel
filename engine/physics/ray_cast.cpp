#include "physics/ray_cast.hpp"

#include <algorithm>
#include <array>
#include <cmath>

namespace voxel {

BoxRayCastHit ray_cast_box(const RayCastQuery& query, const BoxPose& box,
                           float max_fraction) noexcept {
    const Basis inverse_basis = transposed(box.basis);
    const Vec3 origin = inverse_basis * (query.origin - box.center);
    const Vec3 translation = inverse_basis * query.translation;
    const std::array<float, 3> origins{origin.x, origin.y, origin.z};
    const std::array<float, 3> translations{translation.x, translation.y,
                                            translation.z};
    const std::array<float, 3> extents{box.half_extents.x, box.half_extents.y,
                                       box.half_extents.z};
    float entry_fraction = 0.0F;
    float exit_fraction = max_fraction;
    int entry_axis = -1;
    float entry_sign = 0.0F;

    for (int axis = 0; axis < 3; ++axis) {
        const float origin_axis = origins[static_cast<std::size_t>(axis)];
        const float translation_axis =
            translations[static_cast<std::size_t>(axis)];
        const float extent = extents[static_cast<std::size_t>(axis)];
        if (std::fabs(translation_axis) <= 1e-8F) {
            if (origin_axis < -extent || origin_axis > extent) {
                return {};
            }
            continue;
        }

        float first = (-extent - origin_axis) / translation_axis;
        float last = (extent - origin_axis) / translation_axis;
        float normal_sign = -1.0F;
        if (first > last) {
            std::swap(first, last);
            normal_sign = 1.0F;
        }
        if (first > entry_fraction) {
            entry_fraction = first;
            entry_axis = axis;
            entry_sign = normal_sign;
        }
        exit_fraction = std::min(exit_fraction, last);
        if (entry_fraction > exit_fraction) {
            return {};
        }
    }

    if (entry_axis < 0 || entry_fraction <= 0.0F ||
        entry_fraction > max_fraction) {
        return {};
    }

    Vec3 local_normal{};
    if (entry_axis == 0) {
        local_normal.x = entry_sign;
    } else if (entry_axis == 1) {
        local_normal.y = entry_sign;
    } else {
        local_normal.z = entry_sign;
    }
    return {query.origin + query.translation * entry_fraction,
            box.basis * local_normal, entry_fraction, true};
}

} // namespace voxel
