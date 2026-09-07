#pragma once

#include "core/debug_lines.hpp"

#include <cstdint>
#include <optional>
#include <vector>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>
#include <voxel/world_volume.hpp>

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

enum class LightKind : std::uint8_t { Directional, Point, Spot };

struct RenderLight {
    LightKind kind{};
    Vec3 position{};
    Vec3 direction{};
    Color color{};
    float energy{};
    float range{};
    float spot_angle_degrees{};
    float spot_angle_blend{};
    float source_radius{};
    bool shadow{};
    bool lights_scene{};
    bool in_sky{};
};

struct RenderEnvironment {
    BackgroundMode background_mode{};
    Color background{};
    Color ambient{};
    float ambient_energy{};
    AmbientSource ambient_source{};
    Color sky_top{};
    Color sky_horizon{};
    Color sky_ground{};
    float sky_energy{};
    bool ao_enabled{};
    float ao_distance{};
    float ao_intensity{};
    float exposure{};
    Tonemapper tonemapper{};
};

struct RenderGrid {
    VoxelGridHandle handle{};
    const VoxelGrid* grid{};
};

struct RenderWorldVolume {
    bool enabled{};
    Vec3 origin{};
    WorldVolumeDims dims{};
};

struct RenderFrame {
    std::optional<RenderCamera> camera;
    RenderWorldVolume world_volume{};
    std::vector<DebugVertex> debug_vertices;
    std::vector<RenderLight> lights;
    RenderEnvironment environment{};
    std::vector<RenderGrid> grids;
    Extent extent{};
};

} // namespace voxel
