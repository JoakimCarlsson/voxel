#include "physics/mass_properties.hpp"

#include <algorithm>
#include <array>
#include <limits>

namespace voxel {

float box_volume(Vec3 half_extents) noexcept {
    return 8.0F * half_extents.x * half_extents.y * half_extents.z;
}

Basis box_inertia(float mass, Vec3 h) noexcept {
    const float third = mass / 3.0F;
    return {{third * (h.y * h.y + h.z * h.z), 0.0F, 0.0F},
            {0.0F, third * (h.x * h.x + h.z * h.z), 0.0F},
            {0.0F, 0.0F, third * (h.x * h.x + h.y * h.y)}};
}

Basis steiner(float mass, Vec3 offset) noexcept {
    return (scaled_identity(dot(offset, offset)) - outer(offset, offset)) *
           mass;
}

MassProperties
compute_mass_properties(std::span<const BoxShape> shapes) noexcept {
    MassProperties result{};
    float total_mass = 0.0F;
    Vec3 weighted_center{};
    for (const BoxShape& shape : shapes) {
        const float mass =
            shape.material.density * box_volume(shape.half_extents);
        total_mass += mass;
        weighted_center = weighted_center + shape.transform.origin * mass;
    }
    if (total_mass <= 0.0F) {
        result.mass = 1.0F;
        result.inertia = Basis{};
        return result;
    }
    result.valid = true;
    result.mass = total_mass;
    result.center = weighted_center / total_mass;

    Basis inertia = Basis{} * 0.0F;
    result.min_extent = std::numeric_limits<float>::max();
    for (const BoxShape& shape : shapes) {
        const float mass =
            shape.material.density * box_volume(shape.half_extents);
        const Basis& rotation = shape.transform.basis;
        const Basis local = box_inertia(mass, shape.half_extents);
        const Basis rotated = rotation * local * transposed(rotation);
        const Vec3 offset = shape.transform.origin - result.center;
        inertia = inertia + rotated + steiner(mass, offset);

        result.min_extent =
            std::min({result.min_extent, shape.half_extents.x,
                      shape.half_extents.y, shape.half_extents.z});
        const Vec3 h = shape.half_extents;
        const std::array<Vec3, 8> corners{
            Vec3{-h.x, -h.y, -h.z}, Vec3{h.x, -h.y, -h.z},
            Vec3{-h.x, h.y, -h.z},  Vec3{h.x, h.y, -h.z},
            Vec3{-h.x, -h.y, h.z},  Vec3{h.x, -h.y, h.z},
            Vec3{-h.x, h.y, h.z},   Vec3{h.x, h.y, h.z}};
        for (const Vec3 corner : corners) {
            const Vec3 world = rotation * corner + offset;
            result.max_extent = max(result.max_extent, abs(world));
        }
    }
    result.inertia = inertia;
    return result;
}

} // namespace voxel
