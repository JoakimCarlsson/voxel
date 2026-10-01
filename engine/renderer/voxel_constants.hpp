#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t max_sky_lights = 4;

/** Per-frame uniform block shared with the shaders; field offsets are asserted
 * below. */
struct alignas(16) FrameUniforms {
    Mat4 view_projection{};
    Mat4 prev_view_projection{};
    Vec3 camera_position{};
    float z_near{};
    Vec3 camera_right{};
    float near_half_width{};
    Vec3 camera_up{};
    float near_half_height{};
    Vec3 camera_forward{};
    std::uint32_t orthographic{};
    Vec3 prev_camera_position{};
    std::uint32_t frame_index{};
    Vec3 ambient{};
    std::uint32_t light_count{};
    Vec3 sky_top{};
    float sky_energy{};
    Vec3 sky_horizon{};
    float exposure{};
    Vec3 sky_ground{};
    std::uint32_t tonemapper{};
    std::array<std::uint32_t, 2> extent{};
    std::uint32_t grid_count{};
    std::uint32_t history_limit{};
    float voxel_size{};
    float ao_distance{};
    std::uint32_t ao_rays{};
    std::uint32_t background_mode{};
    Vec3 background_color{};
    float ao_intensity{};
    Vec3 world_origin{};
    std::uint32_t world_enabled{};
    std::array<std::uint32_t, 3> world_dims{};
    std::uint32_t light_words{};
    std::uint32_t tile_count_x{};
    std::uint32_t profile_rays{};
    std::uint32_t transmissive_grid_count{};
    std::uint32_t fallback_grid_count{};
    Vec3 volume_origin{};
    float volume_cell{};
    std::array<std::uint32_t, 3> volume_dims{};
    std::uint32_t volume_shadows{};
    Vec3 fog_color{};
    float fog_density{};
    float fog_height{};
    float fog_falloff{};
    float fog_anisotropy{};
    float fog_distance{};
    float fog_ambient{};
    std::uint32_t fog_enabled{};
    Vec2 jitter{};
    float shadow_softness{};
    float taa_history_weight{};
    std::uint32_t taa_enabled{};
    std::uint32_t render_pad{};
    std::uint32_t bloom_enabled{};
    float bloom_threshold{};
    float bloom_intensity{};
    std::uint32_t bloom_pad{};
    std::uint32_t sky_model{};
    float sky_haze{};
    float star_energy{};
    std::uint32_t sky_light_count{};
    float star_rotation_cos{1.0F};
    float star_rotation_sin{};
    float sky_altitude{};
    std::uint32_t sky_pad{};
    std::array<std::array<float, 4>, max_sky_lights> sky_light_direction{};
    std::array<std::array<float, 4>, max_sky_lights> sky_light_radiance{};
    Vec3 star_axis{1.0F, 0.0F, 0.0F};
    std::uint32_t star_pad{};
    std::uint32_t clouds_enabled{};
    float cloud_coverage{};
    float cloud_density{};
    float cloud_type{};
    float cloud_bottom{};
    float cloud_thickness{};
    float cloud_erosion{};
    float cloud_shadow_strength{};
    Vec3 cloud_offset{};
    float cloud_shadow_extent{};
    Vec2 cloud_shadow_origin{};
    std::uint32_t cloud_history_valid{};
    std::uint32_t cloud_shadow_enabled{};
    Vec3 cloud_shadow_direction{};
    std::uint32_t cloud_pad{};
    Vec3 cloud_motion{};
    std::uint32_t cloud_motion_pad{};
    Vec3 atmosphere_rayleigh{};
    float atmosphere_rayleigh_height{};
    Vec3 atmosphere_ozone{};
    float atmosphere_mie_scattering{};
    float atmosphere_ground{};
    float atmosphere_top{};
    float atmosphere_mie_height{};
    float atmosphere_mie_extinction{};
    float atmosphere_mie_g{};
    float cloud_shape_scale{};
    float cloud_detail_scale{};
    float cloud_weather_scale{};
    float cloud_extinction_scale{};
    float cloud_forward_g{};
    float cloud_back_g{};
    float cloud_back_weight{};
    float cloud_sun_scale{};
    float cloud_ambient_scale{};
    std::array<std::uint32_t, 2> cloud_look_pad{};
    Vec3 weather_wind{};
    float wetness{};
    Vec3 snow_color{};
    float puddles{};
    float snow_amount{};
    float covered_wetness{};
    float cover_extent{};
    float cover_base{};
    Vec2 cover_origin{};
    float cover_range{};
    std::uint32_t weather_flags{};
    Vec3 lightning_radiance{};
    float cover_ceiling{};
};

static_assert(sizeof(FrameUniforms) == 928);
static_assert(offsetof(FrameUniforms, weather_wind) == 848);
static_assert(offsetof(FrameUniforms, snow_color) == 864);
static_assert(offsetof(FrameUniforms, snow_amount) == 880);
static_assert(offsetof(FrameUniforms, cover_origin) == 896);
static_assert(offsetof(FrameUniforms, weather_flags) == 908);
static_assert(offsetof(FrameUniforms, lightning_radiance) == 912);
static_assert(offsetof(FrameUniforms, atmosphere_rayleigh) == 752);
static_assert(offsetof(FrameUniforms, atmosphere_ozone) == 768);
static_assert(offsetof(FrameUniforms, atmosphere_ground) == 784);
static_assert(offsetof(FrameUniforms, atmosphere_mie_g) == 800);
static_assert(offsetof(FrameUniforms, cloud_extinction_scale) == 816);
static_assert(offsetof(FrameUniforms, cloud_sun_scale) == 832);
static_assert(offsetof(FrameUniforms, cloud_motion) == 736);
static_assert(offsetof(FrameUniforms, clouds_enabled) == 656);
static_assert(offsetof(FrameUniforms, cloud_bottom) == 672);
static_assert(offsetof(FrameUniforms, cloud_offset) == 688);
static_assert(offsetof(FrameUniforms, cloud_shadow_extent) == 700);
static_assert(offsetof(FrameUniforms, cloud_shadow_origin) == 704);
static_assert(offsetof(FrameUniforms, cloud_history_valid) == 712);
static_assert(offsetof(FrameUniforms, cloud_shadow_direction) == 720);
static_assert(offsetof(FrameUniforms, star_axis) == 640);
static_assert(offsetof(FrameUniforms, sky_model) == 480);
static_assert(offsetof(FrameUniforms, sky_light_count) == 492);
static_assert(offsetof(FrameUniforms, star_rotation_cos) == 496);
static_assert(offsetof(FrameUniforms, sky_altitude) == 504);
static_assert(offsetof(FrameUniforms, sky_light_direction) == 512);
static_assert(offsetof(FrameUniforms, sky_light_radiance) == 576);
static_assert(offsetof(FrameUniforms, bloom_enabled) == 464);
static_assert(offsetof(FrameUniforms, bloom_threshold) == 468);
static_assert(offsetof(FrameUniforms, bloom_intensity) == 472);
static_assert(offsetof(FrameUniforms, fog_color) == 400);
static_assert(offsetof(FrameUniforms, fog_density) == 412);
static_assert(offsetof(FrameUniforms, fog_height) == 416);
static_assert(offsetof(FrameUniforms, fog_ambient) == 432);
static_assert(offsetof(FrameUniforms, fog_enabled) == 436);
static_assert(offsetof(FrameUniforms, jitter) == 440);
static_assert(offsetof(FrameUniforms, shadow_softness) == 448);
static_assert(offsetof(FrameUniforms, taa_history_weight) == 452);
static_assert(offsetof(FrameUniforms, taa_enabled) == 456);
static_assert(offsetof(FrameUniforms, volume_origin) == 368);
static_assert(offsetof(FrameUniforms, volume_cell) == 380);
static_assert(offsetof(FrameUniforms, volume_dims) == 384);
static_assert(offsetof(FrameUniforms, volume_shadows) == 396);
static_assert(offsetof(FrameUniforms, prev_view_projection) == 64);
static_assert(offsetof(FrameUniforms, camera_position) == 128);
static_assert(offsetof(FrameUniforms, z_near) == 140);
static_assert(offsetof(FrameUniforms, camera_right) == 144);
static_assert(offsetof(FrameUniforms, camera_up) == 160);
static_assert(offsetof(FrameUniforms, camera_forward) == 176);
static_assert(offsetof(FrameUniforms, orthographic) == 188);
static_assert(offsetof(FrameUniforms, prev_camera_position) == 192);
static_assert(offsetof(FrameUniforms, frame_index) == 204);
static_assert(offsetof(FrameUniforms, ambient) == 208);
static_assert(offsetof(FrameUniforms, light_count) == 220);
static_assert(offsetof(FrameUniforms, sky_top) == 224);
static_assert(offsetof(FrameUniforms, sky_horizon) == 240);
static_assert(offsetof(FrameUniforms, exposure) == 252);
static_assert(offsetof(FrameUniforms, sky_ground) == 256);
static_assert(offsetof(FrameUniforms, tonemapper) == 268);
static_assert(offsetof(FrameUniforms, extent) == 272);
static_assert(offsetof(FrameUniforms, grid_count) == 280);
static_assert(offsetof(FrameUniforms, history_limit) == 284);
static_assert(offsetof(FrameUniforms, voxel_size) == 288);
static_assert(offsetof(FrameUniforms, ao_rays) == 296);
static_assert(offsetof(FrameUniforms, background_mode) == 300);
static_assert(offsetof(FrameUniforms, background_color) == 304);
static_assert(offsetof(FrameUniforms, ao_intensity) == 316);
static_assert(offsetof(FrameUniforms, world_origin) == 320);
static_assert(offsetof(FrameUniforms, world_enabled) == 332);
static_assert(offsetof(FrameUniforms, world_dims) == 336);
static_assert(offsetof(FrameUniforms, light_words) == 348);
static_assert(offsetof(FrameUniforms, tile_count_x) == 352);
static_assert(offsetof(FrameUniforms, transmissive_grid_count) == 360);
static_assert(offsetof(FrameUniforms, fallback_grid_count) == 364);

/** GPU layout of a light with precomputed radiance, inverse squared range and
 * spot cone. */
struct alignas(16) GpuLight {
    Vec3 position{};
    std::uint32_t kind{};
    Vec3 direction{};
    float range{};
    Vec3 radiance{};
    float inv_range_sq{};
    float spot_scale{};
    float spot_offset{};
    float source_radius{};
    std::uint32_t flags{};

    /** @brief Compares every field for equality. */
    [[nodiscard]] constexpr bool
    operator==(const GpuLight&) const noexcept = default;
};

static_assert(sizeof(GpuLight) == 64);
static_assert(offsetof(GpuLight, kind) == 12);
static_assert(offsetof(GpuLight, direction) == 16);
static_assert(offsetof(GpuLight, range) == 28);
static_assert(offsetof(GpuLight, radiance) == 32);
static_assert(offsetof(GpuLight, inv_range_sq) == 44);
static_assert(offsetof(GpuLight, spot_scale) == 48);
static_assert(offsetof(GpuLight, spot_offset) == 52);
static_assert(offsetof(GpuLight, source_radius) == 56);
static_assert(offsetof(GpuLight, flags) == 60);

inline constexpr std::uint32_t light_flag_shadow = 1U;
inline constexpr std::uint32_t light_flag_lights_scene = 2U;
inline constexpr std::uint32_t light_flag_in_sky = 4U;
inline constexpr std::uint32_t light_flag_cloud_shadow = 8U;

inline constexpr std::uint32_t cloud_shadow_size = 256;
inline constexpr std::uint32_t cover_map_size = 256;
inline constexpr std::uint32_t weather_flag_surface = 1U;
inline constexpr std::uint32_t weather_flag_sharp = 2U;
inline constexpr std::uint32_t weather_flag_cover = 4U;
inline constexpr float cover_map_snap = 16.0F;
inline constexpr float cover_map_below = 96.0F;
inline constexpr float cover_map_range = 192.0F;
inline constexpr float cover_map_floor = -1.0e4F;

/** GPU table entry locating a grid's voxels and palette and holding its
 * transform basis. */
struct alignas(16) GridRecord {
    Vec3 origin{};
    std::uint32_t voxel_word_offset{};
    std::array<std::uint32_t, 3> dims{};
    std::uint32_t palette_offset{};
    Vec3 basis_x{1.0F, 0.0F, 0.0F};
    float inverse_x{1.0F};
    Vec3 basis_y{0.0F, 1.0F, 0.0F};
    float inverse_y{1.0F};
    Vec3 basis_z{0.0F, 0.0F, 1.0F};
    float inverse_z{1.0F};
};

static_assert(sizeof(GridRecord) == 80);
static_assert(offsetof(GridRecord, voxel_word_offset) == 12);
static_assert(offsetof(GridRecord, dims) == 16);
static_assert(offsetof(GridRecord, palette_offset) == 28);
static_assert(offsetof(GridRecord, basis_x) == 32);
static_assert(offsetof(GridRecord, basis_y) == 48);
static_assert(offsetof(GridRecord, basis_z) == 64);

/** GPU layout of one palette material. */
struct alignas(16) GpuPaletteEntry {
    Color color{};
    float emissive{};
    float roughness{1.0F};
    float metallic{};
    float transmission{};
    float pad1{};
};

static_assert(sizeof(GpuPaletteEntry) == 32);
static_assert(offsetof(GpuPaletteEntry, emissive) == 12);
static_assert(offsetof(GpuPaletteEntry, roughness) == 16);
static_assert(offsetof(GpuPaletteEntry, metallic) == 20);
static_assert(offsetof(GpuPaletteEntry, transmission) == 24);

inline constexpr std::uint32_t palette_entry_vec4s =
    sizeof(GpuPaletteEntry) / sizeof(std::array<float, 4>);

static_assert(palette_entry_vec4s == 2);

/** @brief Converts a material to its GPU layout, clamping emissive, roughness,
 * metallic and transmission to valid ranges. */
[[nodiscard]] GpuPaletteEntry
make_gpu_palette_entry(const Material& material) noexcept;

inline constexpr std::uint32_t default_history_limit = 32;

/** State carried between frames for temporal effects: previous camera, frame
 * counter, exposure and cloud motion. */
struct FrameHistory {
    Mat4 view_projection{identity()};
    Vec3 camera_position{};
    std::uint32_t frame_index{};
    std::uint32_t history_limit{default_history_limit};
    float auto_exposure{};
    Vec3 cloud_offset{};
    Vec3 cloud_motion{};
    bool cloud_history_valid{};
};

inline constexpr std::uint32_t light_tile_size = 8;
inline constexpr std::uint32_t ambient_occlusion_rays = 2;

/** @brief Returns the average radiance of the gradient sky, weighting the
 * horizon double, scaled by the sky energy. */
[[nodiscard]] Vec3 sky_ambient(const RenderEnvironment& environment) noexcept;
/** @brief Returns the ambient radiance from the environment color or sky,
 * dimmed by cloud coverage. */
[[nodiscard]] Vec3 ambient_radiance(const RenderFrame& frame) noexcept;
/** @brief Returns the adapted auto exposure multiplier, or one when exposure is
 * not automatic or not yet adapted. */
[[nodiscard]] float auto_exposure_factor(const RenderEnvironment& environment,
                                         const FrameHistory& history) noexcept;
/** @brief Returns the cloud offset moved by the wind over the frame's delta
 * time; unchanged when clouds are disabled. */
[[nodiscard]] Vec3 advance_cloud_offset(Vec3 offset,
                                        const RenderFrame& frame) noexcept;
/** @brief Returns the cloud shadow map origin on the ground plane, snapped to
 * texels around the camera. */
[[nodiscard]] Vec2 cloud_shadow_origin(const RenderFrame& frame) noexcept;
/** @brief Returns the cover map side length, large enough for the weather
 * setting and all cover-stopped particle fields, clamped to the allowed range.
 */
[[nodiscard]] float cover_map_extent(const RenderFrame& frame) noexcept;
/** @brief Returns the cover map origin on the ground plane, snapped to texels
 * around the camera. */
[[nodiscard]] Vec2 cover_map_origin(const RenderFrame& frame) noexcept;
/** @brief Returns the cover map's lowest height, snapped below the camera. */
[[nodiscard]] float cover_map_base(const RenderFrame& frame) noexcept;
/** @brief Returns the highest point of the world volume and all grids, or the
 * floor value when the scene has none. */
[[nodiscard]] float cover_map_ceiling(const RenderFrame& frame) noexcept;
/** @brief Returns true when any particle field stops at cover. */
[[nodiscard]] bool particles_use_cover(const RenderFrame& frame) noexcept;
/** @brief Returns true when any particle field, impact or particle uses the
 * sharp layer. */
[[nodiscard]] bool particles_are_sharp(const RenderFrame& frame) noexcept;
/** @brief Returns the weather pass flags: surface wetness or snow, sharp
 * particles, and cover map need. */
[[nodiscard]] std::uint32_t weather_flags(const RenderFrame& frame) noexcept;

/** @brief Returns the camera view projection with the temporal anti-aliasing
 * jitter applied, or identity without a camera. */
[[nodiscard]] Mat4
jittered_view_projection(const RenderFrame& frame,
                         const FrameHistory& history) noexcept;
/** A metered average log luminance and the time elapsed since the last sample.
 */
struct ExposureSample {
    float average_log_luminance{};
    float delta_seconds{};
};

/** @brief Moves the exposure toward the metered target, clamped to the
 * settings, blending exponentially by speed and elapsed time; snaps to the
 * target when no exposure exists yet. */
[[nodiscard]] float adapt_exposure(float current, const ExposureSample& sample,
                                   const AutoExposure& settings) noexcept;
/** @brief Builds the frame uniform block from the frame, history and grid
 * count; particle volume and grid index fields are left for the caller. */
[[nodiscard]] FrameUniforms
make_frame_uniforms(const RenderFrame& frame, const FrameHistory& history,
                    std::uint32_t grid_count) noexcept;
/** @brief Converts a light to its GPU layout, folding energy and transmittance
 * into radiance and deriving the spot cone. */
[[nodiscard]] GpuLight make_gpu_light(const RenderLight& light) noexcept;

} // namespace voxel
