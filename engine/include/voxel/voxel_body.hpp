#pragma once

#include <cstddef>
#include <cstdint>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

/** @brief How a voxel body moves. */
enum class VoxelBodyKind : std::uint8_t { Static, Dynamic, Kinematic };

/** @brief Creation parameters for a voxel body. */
struct VoxelBodyConfig {
    GridDims dims{};
    Transform transform{};
    VoxelBodyKind kind{VoxelBodyKind::Static};
    std::int32_t anchor_below{-1};
};

/** @brief Tuning for impact-driven voxel destruction. */
struct DestructionSettings {
    bool enabled{true};
    float minimum_impact_speed{2.0F};
    float stress_falloff_radius{0.15F};
    float maximum_damage_radius{0.4F};
};

/** @brief Counters of destruction work in a step. */
struct DestructionStats {
    std::uint32_t impacts{};
    std::uint32_t failed_voxels{};
    std::uint32_t bodies_created{};
};

inline constexpr std::size_t voxel_break_limit = 4096;

/** @brief A voxel that broke off a body. */
struct VoxelBreak {
    EntityHandle entity{};
    VoxelBodyHandle body{};
    Vec3 position{};
    Vec3 velocity{};
    MaterialId material{};
    Color color{};
};

/** @brief A piece separated from a voxel body. */
struct VoxelBodySplit {
    EntityHandle source{};
    EntityHandle piece{};
    VoxelBodyHandle body{};
    bool retained_source{};
};

} // namespace voxel
