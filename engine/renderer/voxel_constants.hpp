#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

struct alignas(16) FrameUniforms {
    Mat4 view_projection{};
    Vec3 camera_position{};
    float z_near{};
    Vec3 camera_right{};
    float near_half_width{};
    Vec3 camera_up{};
    float near_half_height{};
    Vec3 camera_forward{};
    std::uint32_t orthographic{};
    Vec3 sun_direction{};
    float sun_energy{};
    Vec3 sun_color{};
    float ambient_energy{};
    Vec3 ambient_color{};
    float pad{};
};

static_assert(sizeof(FrameUniforms) == 176);
static_assert(offsetof(FrameUniforms, view_projection) == 0);
static_assert(offsetof(FrameUniforms, camera_position) == 64);
static_assert(offsetof(FrameUniforms, z_near) == 76);
static_assert(offsetof(FrameUniforms, camera_right) == 80);
static_assert(offsetof(FrameUniforms, near_half_width) == 92);
static_assert(offsetof(FrameUniforms, camera_up) == 96);
static_assert(offsetof(FrameUniforms, near_half_height) == 108);
static_assert(offsetof(FrameUniforms, camera_forward) == 112);
static_assert(offsetof(FrameUniforms, orthographic) == 124);
static_assert(offsetof(FrameUniforms, sun_direction) == 128);
static_assert(offsetof(FrameUniforms, sun_energy) == 140);
static_assert(offsetof(FrameUniforms, sun_color) == 144);
static_assert(offsetof(FrameUniforms, ambient_energy) == 156);
static_assert(offsetof(FrameUniforms, ambient_color) == 160);

struct alignas(16) GridPushConstants {
    Vec3 grid_origin{};
    float voxel_size{};
    std::array<std::uint32_t, 3> grid_dims{};
    std::uint32_t pad{};
};

static_assert(sizeof(GridPushConstants) == 32);
static_assert(offsetof(GridPushConstants, voxel_size) == 12);
static_assert(offsetof(GridPushConstants, grid_dims) == 16);

[[nodiscard]] FrameUniforms
make_frame_uniforms(const RenderFrame& frame) noexcept;
[[nodiscard]] GridPushConstants
make_grid_push_constants(const VoxelGrid& grid) noexcept;

} // namespace voxel
