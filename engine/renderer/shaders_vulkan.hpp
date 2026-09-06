#pragma once

#include <cstdint>

namespace voxel::shaders {

inline constexpr std::uint32_t fullscreen_vert[] =
#include "voxel_shaders/fullscreen.vert.inc"
    ;

inline constexpr std::uint32_t voxel_raymarch_frag[] =
#include "voxel_shaders/voxel_raymarch.frag.inc"
    ;

} // namespace voxel::shaders
