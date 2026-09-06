#pragma once

#include <cstdint>
#include <optional>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

struct Extent {
    std::uint32_t width{};
    std::uint32_t height{};
};

struct RenderCamera {
    Vec3 position{};
    Vec3 right{};
    Vec3 up{};
    Vec3 forward{};
    Vec2 near_half_extents{};
    float z_near{};
    Mat4 view_projection{};
    bool orthographic{};
};

struct RenderLight {
    Vec3 direction{};
    Color color{};
    float energy{};
    bool enabled{};
};

struct RenderEnvironment {
    Color background{};
    Color ambient{};
    float ambient_energy{};
};

struct RenderGrid {
    VoxelGridHandle handle{};
    const VoxelGrid* grid{};
};

struct RenderFrame {
    std::optional<RenderCamera> camera;
    RenderLight sun{};
    RenderEnvironment environment{};
    std::vector<RenderGrid> grids;
    Extent extent{};
};

} // namespace voxel
