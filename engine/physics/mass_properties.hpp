#pragma once

#include <span>
#include <voxel/box_shape.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** Aggregate mass, centre of mass, inertia and extents of a compound of boxes.
 */
struct MassProperties {
    float mass{};
    Vec3 center{};
    Basis inertia{};
    float min_extent{};
    Vec3 max_extent{};
    bool valid{};
};

/**
 * @brief Volume of a box.
 * @param half_extents Half size along each local axis.
 * @return Volume in cubic metres.
 */
[[nodiscard]] float box_volume(Vec3 half_extents) noexcept;
/**
 * @brief Inertia tensor of a solid box about its own centre.
 * @param mass Mass of the box.
 * @param half_extents Half size along each local axis.
 * @return Diagonal inertia tensor in the box frame.
 */
[[nodiscard]] Basis box_inertia(float mass, Vec3 half_extents) noexcept;
/**
 * @brief Parallel-axis term that moves an inertia tensor by an offset.
 * @param mass Mass being displaced.
 * @param offset Displacement from the reference point.
 * @return Inertia tensor to add to the centroidal tensor.
 */
[[nodiscard]] Basis steiner(float mass, Vec3 offset) noexcept;
/**
 * @brief Combines box shapes into one set of mass properties.
 * @param shapes Boxes whose material density and volume define their mass.
 * @return Properties about the combined centre of mass; when the total mass is
 * not positive, mass is 1, inertia is identity and valid is false.
 */
[[nodiscard]] MassProperties
compute_mass_properties(std::span<const BoxShape> shapes) noexcept;

} // namespace voxel
