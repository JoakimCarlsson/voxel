#pragma once

#include "renderer/render_frame.hpp"

#include <cstddef>
#include <cstdint>
#include <memory>
#include <vector>
#include <voxel/environment.hpp>
#include <voxel/image.hpp>
#include <voxel/material.hpp>
#include <voxel/math.hpp>
#include <voxel/particles.hpp>

namespace voxel {

/*
 * The RenderFrame as the Rust world renderer reads it, across the C ABI. The
 * structs mirror `RenderFrameC` and its parts in
 * `engine/rust/voxel_native/src/ffi/render_frame.rs`; where a public type
 * already has the layout, it is used directly. Every flag is a 32-bit
 * integer, every enumeration its 32-bit discriminant, and every array a
 * pointer and a count into memory C++ owns: the scene's voxels, palettes and
 * particles, and the per-frame arrays a RenderFrameWire keeps. Rust reads
 * them during the call it is handed the frame to and keeps nothing.
 */

/** Bits of RenderBridgeLight::flags. */
inline constexpr std::uint32_t render_light_flag_shadow = 1U;
inline constexpr std::uint32_t render_light_flag_casts_cloud_shadow = 1U << 1U;
inline constexpr std::uint32_t render_light_flag_cloud_shadow = 1U << 2U;
inline constexpr std::uint32_t render_light_flag_lights_scene = 1U << 3U;
inline constexpr std::uint32_t render_light_flag_in_sky = 1U << 4U;

/** Bits of RenderBridgeParticleStyle::flags. */
inline constexpr std::uint32_t render_style_flag_self_shadow = 1U;
inline constexpr std::uint32_t render_style_flag_receive_shadows = 1U << 1U;
inline constexpr std::uint32_t render_style_flag_cast_shadows = 1U << 2U;

/** RenderCamera with the orthographic flag as an integer. */
struct RenderBridgeCamera {
    Vec3 position;
    Vec3 right;
    Vec3 up;
    Vec3 forward;
    Vec2 near_half_extents;
    float z_near;
    Mat4 view_projection;
    std::uint32_t orthographic;
};

/** RenderLight with its kind as an integer and its flags as bits. */
struct RenderBridgeLight {
    std::uint32_t kind;
    Vec3 position;
    Vec3 direction;
    Color color;
    float energy;
    float range;
    float spot_angle_degrees;
    float spot_angle_blend;
    float source_radius;
    Vec3 transmittance;
    std::uint32_t flags;
};

/** Fog with the enabled flag as an integer. */
struct RenderBridgeFog {
    std::uint32_t enabled;
    Color color;
    float density;
    float height;
    float falloff;
    float anisotropy;
    float distance;
    float ambient;
};

/** Clouds with the enabled flag as an integer. */
struct RenderBridgeClouds {
    std::uint32_t enabled;
    float coverage;
    float density;
    float type;
    float bottom;
    float thickness;
    float erosion;
    Vec3 wind;
    float shadow;
    float shape_scale;
    float detail_scale;
    float weather_scale;
    float extinction;
    float forward_scattering;
    float back_scattering;
    float back_weight;
    float sun_scale;
    float ambient_scale;
    float ambient_dimming;
    float shadow_extent;
};

/** RenderEnvironment with integer enumerations and flags, and the cloud
 * weather map as a pointer to its pixels and a key that names it. */
struct RenderBridgeEnvironment {
    std::uint32_t background_mode;
    Color background;
    Color ambient;
    float ambient_energy;
    std::uint32_t ambient_source;
    std::uint32_t sky_model;
    Color sky_top;
    Color sky_horizon;
    Color sky_ground;
    float sky_energy;
    float sky_haze;
    float star_energy;
    Vec3 star_axis;
    float star_rotation;
    std::uint32_t ao_enabled;
    float ao_distance;
    float ao_intensity;
    std::uint32_t soft_shadows_enabled;
    float shadow_softness;
    std::uint32_t taa_enabled;
    float taa_history_weight;
    std::uint32_t bloom_enabled;
    float bloom_threshold;
    float bloom_intensity;
    float exposure;
    std::uint32_t exposure_mode;
    AutoExposure auto_exposure;
    std::uint32_t tonemapper;
    RenderBridgeFog fog;
    RenderBridgeClouds clouds;
    Atmosphere atmosphere;
    std::uint32_t weather_map_width;
    std::uint32_t weather_map_height;
    const std::uint8_t* weather_map_pixels;
    std::size_t weather_map_byte_count;
    std::uint64_t weather_map_key;
};

/** Weather with its surface weather and lightning flattened. */
struct RenderBridgeWeather {
    Vec3 wind;
    float wetness;
    float puddles;
    float snow;
    float covered_wetness;
    Color snow_color;
    float flash;
    Color lightning_color;
    float cover_extent;
};

/** A grid as pointers into the VoxelGrid's own storage. */
struct RenderBridgeGrid {
    std::uint32_t handle_index;
    std::uint32_t handle_generation;
    GridDims dims;
    Transform transform;
    const MaterialId* materials;
    std::size_t material_count;
    const Material* palette;
    std::size_t palette_count;
    std::uint64_t version;
    std::uint64_t transform_version;
};

/** RenderWorldVolume with the enabled flag as an integer. */
struct RenderBridgeWorldVolume {
    std::uint32_t enabled;
    Vec3 origin;
    WorldVolumeDims dims;
};

/** RenderParticleStyle with integer enumerations and its flags as bits. */
struct RenderBridgeParticleStyle {
    std::uint32_t sprite;
    std::uint32_t billboard;
    std::uint32_t shading;
    std::uint32_t blend;
    std::uint32_t layer;
    float size;
    float energy;
    float emission;
    float velocity_stretch;
    float soft_distance;
    float density;
    float ambient_share;
    float scatter_anisotropy;
    float scatter_floor;
    std::uint32_t flags;
};

/** RenderParticleImpact with its style in the bridge layout. */
struct RenderBridgeParticleImpact {
    std::uint32_t count;
    RenderBridgeParticleStyle style;
    float lifetime;
    float size;
    float scale_minimum;
    float scale_maximum;
    Color color[particle_impact_samples];
    float alpha[particle_impact_samples];
    float scale[particle_impact_samples];
};

/** ParticleField with its flag and cover mode as integers. */
struct RenderBridgeFieldSettings {
    std::uint32_t enabled;
    Vec3 extents;
    float density;
    Vec3 velocity;
    float speed_random;
    float size_random;
    Vec3 sway;
    float sway_frequency;
    float twinkle;
    float twinkle_rate;
    float alpha;
    float edge_fade;
    float near_fade_start;
    float near_fade_end;
    float minimum_pixels;
    std::uint32_t cover;
    float impact_ratio;
};

/** RenderParticleField with its parts in the bridge layout. */
struct RenderBridgeParticleField {
    RenderBridgeFieldSettings field;
    RenderBridgeParticleStyle style;
    Vec3 center;
    Vec3 wind;
    Color color;
    std::uint32_t seed;
    std::uint32_t count;
    ParticleFieldState state;
    Color palette[particle_field_ramp_samples];
    float palette_alpha[particle_field_ramp_samples];
    RenderBridgeParticleImpact impact;
};

/** RenderFrame with its arrays as pointers and counts. */
struct RenderBridgeFrame {
    std::uint32_t has_camera;
    RenderBridgeCamera camera;
    RenderBridgeWorldVolume world_volume;
    RenderBridgeEnvironment environment;
    RenderBridgeWeather weather;
    const RenderBridgeLight* lights;
    std::size_t light_count;
    const RenderBridgeGrid* grids;
    std::size_t grid_count;
    const RenderBridgeParticleStyle* particle_styles;
    std::size_t particle_style_count;
    const RenderParticle* particles;
    std::size_t particle_count;
    const RenderBridgeParticleField* particle_fields;
    std::size_t particle_field_count;
    std::uint32_t extent_width;
    std::uint32_t extent_height;
    float delta_seconds;
};

static_assert(sizeof(RenderBridgeCamera) == 128);
static_assert(offsetof(RenderBridgeCamera, view_projection) == 60);
static_assert(sizeof(RenderBridgeLight) == 76);
static_assert(sizeof(RenderBridgeFog) == 40);
static_assert(sizeof(RenderBridgeClouds) == 88);
static_assert(sizeof(Atmosphere) == 36);
static_assert(sizeof(AutoExposure) == 16);
static_assert(sizeof(RenderBridgeEnvironment) == 368);
static_assert(offsetof(RenderBridgeEnvironment, fog) == 172);
static_assert(offsetof(RenderBridgeEnvironment, weather_map_pixels) == 344);
static_assert(sizeof(RenderBridgeWeather) == 60);
static_assert(sizeof(RenderBridgeGrid) == 120);
static_assert(offsetof(RenderBridgeGrid, materials) == 72);
static_assert(sizeof(RenderBridgeWorldVolume) == 28);
static_assert(sizeof(RenderBridgeParticleStyle) == 60);
static_assert(sizeof(RenderBridgeParticleImpact) == 240);
static_assert(sizeof(RenderBridgeFieldSettings) == 92);
static_assert(sizeof(ParticleFieldState) == 40);
static_assert(sizeof(RenderBridgeParticleField) == 732);
static_assert(offsetof(RenderBridgeParticleField, impact) == 492);
static_assert(sizeof(RenderParticle) == 60);
static_assert(offsetof(RenderParticle, style) == 48);
static_assert(sizeof(Material) == 48);
static_assert(offsetof(Material, transmission) == 44);
static_assert(sizeof(Transform) == 48);
static_assert(sizeof(RenderBridgeFrame) == 688);
static_assert(offsetof(RenderBridgeFrame, environment) == 160);
static_assert(offsetof(RenderBridgeFrame, lights) == 592);
static_assert(offsetof(RenderBridgeFrame, extent_width) == 672);

extern "C" {

/**
 * @brief Checks that the Rust renderer can read a bridge frame: every array
 * present, every enumeration known, every grid's voxel count its size and its
 * palette count 256.
 * @param frame The frame; null is reported, not dereferenced.
 * @return Zero when it can, otherwise the exception class in the high byte (2
 * `std::invalid_argument`, 0xFF internal) and the cause in the low byte: 1 a
 * null array, 2 an unknown enumeration, 3 an inconsistent grid.
 */
std::int32_t voxel_render_frame_check(const RenderBridgeFrame* frame);

} // extern "C"

/**
 * @brief Converts the authored settings of a particle field to their bridge
 * layout.
 * @param field Settings to convert.
 */
[[nodiscard]] RenderBridgeFieldSettings
bridge_field_settings(const ParticleField& field);

/**
 * Builds the bridge view of a RenderFrame and keeps the per-frame arrays it
 * points into alive until the next fill. The view also points into the scene's
 * grids and particles, so it is valid only as long as the RenderFrame is. One
 * wire lives as long as the renderer it feeds: it holds the cloud weather map
 * it last saw, so the map's address, which is its key, cannot be reused by a
 * different image while the renderer remembers it.
 */
class RenderFrameWire final {
  public:
    /**
     * @brief Fills the bridge view of a frame.
     * @param frame Frame to describe; it must outlive the returned view.
     * @return The view, valid until the next fill or the wire's destruction.
     */
    [[nodiscard]] const RenderBridgeFrame& fill(const RenderFrame& frame);

  private:
    std::vector<RenderBridgeLight> lights_;
    std::vector<RenderBridgeGrid> grids_;
    std::vector<RenderBridgeParticleStyle> styles_;
    std::vector<RenderBridgeParticleField> fields_;
    std::shared_ptr<const Image> weather_map_;
    RenderBridgeFrame frame_{};
};

} // namespace voxel
