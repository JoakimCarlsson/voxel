#pragma once

#include <cstdint>

namespace voxel::shaders {

inline constexpr std::uint32_t ui_vert[] =
#include "voxel_shaders/ui.vert.inc"
    ;

inline constexpr std::uint32_t ui_frag[] =
#include "voxel_shaders/ui.frag.inc"
    ;

inline constexpr std::uint32_t fullscreen_vert[] =
#include "voxel_shaders/fullscreen.vert.inc"
    ;

inline constexpr std::uint32_t grid_box_vert[] =
#include "voxel_shaders/grid_box.vert.inc"
    ;

inline constexpr std::uint32_t primary_frag[] =
#include "voxel_shaders/primary.frag.inc"
    ;

inline constexpr std::uint32_t primary_front_frag[] =
#include "voxel_shaders/primary_front.frag.inc"
    ;

inline constexpr std::uint32_t lighting_comp[] =
#include "voxel_shaders/lighting.comp.inc"
    ;

inline constexpr std::uint32_t visibility_comp[] =
#include "voxel_shaders/visibility.comp.inc"
    ;

inline constexpr std::uint32_t temporal_comp[] =
#include "voxel_shaders/temporal.comp.inc"
    ;

inline constexpr std::uint32_t atrous_comp[] =
#include "voxel_shaders/atrous.comp.inc"
    ;

inline constexpr std::uint32_t light_cluster_comp[] =
#include "voxel_shaders/light_cluster.comp.inc"
    ;

inline constexpr std::uint32_t world_build_comp[] =
#include "voxel_shaders/world_build.comp.inc"
    ;

inline constexpr std::uint32_t world_downsample_comp[] =
#include "voxel_shaders/world_downsample.comp.inc"
    ;

inline constexpr std::uint32_t world_gather_comp[] =
#include "voxel_shaders/world_gather.comp.inc"
    ;

inline constexpr std::uint32_t particle_light_comp[] =
#include "voxel_shaders/particle_light.comp.inc"
    ;

inline constexpr std::uint32_t particle_vert[] =
#include "voxel_shaders/particle.vert.inc"
    ;

inline constexpr std::uint32_t particle_frag[] =
#include "voxel_shaders/particle.frag.inc"
    ;

inline constexpr std::uint32_t fog_shadow_comp[] =
#include "voxel_shaders/fog_shadow.comp.inc"
    ;

inline constexpr std::uint32_t fog_march_comp[] =
#include "voxel_shaders/fog_march.comp.inc"
    ;

inline constexpr std::uint32_t fog_resolve_comp[] =
#include "voxel_shaders/fog_resolve.comp.inc"
    ;

inline constexpr std::uint32_t composite_frag[] =
#include "voxel_shaders/composite.frag.inc"
    ;

inline constexpr std::uint32_t composite_comp[] =
#include "voxel_shaders/composite.comp.inc"
    ;

inline constexpr std::uint32_t bloom_down_comp[] =
#include "voxel_shaders/bloom_down.comp.inc"
    ;

inline constexpr std::uint32_t bloom_up_comp[] =
#include "voxel_shaders/bloom_up.comp.inc"
    ;

inline constexpr std::uint32_t taa_comp[] =
#include "voxel_shaders/taa.comp.inc"
    ;

inline constexpr std::uint32_t exposure_meter_comp[] =
#include "voxel_shaders/exposure_meter.comp.inc"
    ;

inline constexpr std::uint32_t cloud_noise_comp[] =
#include "voxel_shaders/cloud_noise.comp.inc"
    ;

inline constexpr std::uint32_t cover_map_comp[] =
#include "voxel_shaders/cover_map.comp.inc"
    ;

inline constexpr std::uint32_t reflection_comp[] =
#include "voxel_shaders/reflection.comp.inc"
    ;

inline constexpr std::uint32_t particle_field_vert[] =
#include "voxel_shaders/particle_field.vert.inc"
    ;

inline constexpr std::uint32_t particle_impact_vert[] =
#include "voxel_shaders/particle_impact.vert.inc"
    ;

inline constexpr std::uint32_t particle_field_frag[] =
#include "voxel_shaders/particle_field.frag.inc"
    ;

inline constexpr std::uint32_t cloud_shadow_comp[] =
#include "voxel_shaders/cloud_shadow.comp.inc"
    ;

inline constexpr std::uint32_t cloud_march_comp[] =
#include "voxel_shaders/cloud_march.comp.inc"
    ;

inline constexpr std::uint32_t cloud_resolve_comp[] =
#include "voxel_shaders/cloud_resolve.comp.inc"
    ;

} // namespace voxel::shaders
