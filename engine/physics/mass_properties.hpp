#pragma once

#include <span>
#include <voxel/box_shape.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct MassProperties {
    float mass{};
    Vec3 center{};
    Basis inertia{};
    float min_extent{};
    Vec3 max_extent{};
    bool valid{};
};

[[nodiscard]] float box_volume(Vec3 half_extents) noexcept;
[[nodiscard]] Basis box_inertia(float mass, Vec3 half_extents) noexcept;
[[nodiscard]] Basis steiner(float mass, Vec3 offset) noexcept;
[[nodiscard]] MassProperties
compute_mass_properties(std::span<const BoxShape> shapes) noexcept;

} // namespace voxel
