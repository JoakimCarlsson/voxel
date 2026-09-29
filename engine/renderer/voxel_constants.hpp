#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t max_sky_lights = 4;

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
    float precipitation_intensity{};
    Vec3 precipitation_color{};
    float precipitation_brightness{};
    std::uint32_t precipitation_kind{};
    float precipitation_fall_speed{};
    float precipitation_size{};
    float precipitation_streak{};
    float precipitation_radius{};
    float precipitation_height{};
    float precipitation_wind_drift{};
    std::uint32_t precipitation_drop_count{};
    Vec3 snow_color{};
    float wetness{};
    float puddles{};
    float snow_amount{};
    float sheltered_wetness{};
    float shelter_extent{};
    Vec2 shelter_origin{};
    float shelter_base{};
    float shelter_range{};
    Vec3 lightning_radiance{};
    float weather_time{};
    std::uint32_t weather_flags{};
    float weather_drift_x{};
    float weather_drift_z{};
    float weather_fall{};
};

static_assert(sizeof(FrameUniforms) == 992);
static_assert(offsetof(FrameUniforms, weather_wind) == 848);
static_assert(offsetof(FrameUniforms, precipitation_color) == 864);
static_assert(offsetof(FrameUniforms, precipitation_kind) == 880);
static_assert(offsetof(FrameUniforms, precipitation_radius) == 896);
static_assert(offsetof(FrameUniforms, precipitation_drop_count) == 908);
static_assert(offsetof(FrameUniforms, snow_color) == 912);
static_assert(offsetof(FrameUniforms, puddles) == 928);
static_assert(offsetof(FrameUniforms, shelter_origin) == 944);
static_assert(offsetof(FrameUniforms, lightning_radiance) == 960);
static_assert(offsetof(FrameUniforms, weather_flags) == 976);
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
inline constexpr std::uint32_t weather_cover_size = 256;
inline constexpr std::uint32_t weather_flag_surface = 1U;
inline constexpr std::uint32_t weather_flag_precipitation = 2U;
inline constexpr std::uint32_t weather_flag_cover = 4U;
inline constexpr float precipitation_density = 3.0F;
inline constexpr float weather_drift_wrap = 16384.0F;
inline constexpr std::uint32_t precipitation_max_drops = 131072;
inline constexpr std::uint32_t precipitation_drop_vertices = 6;
inline constexpr float weather_time_wrap = 4096.0F;
inline constexpr float weather_cover_snap = 16.0F;
inline constexpr float weather_cover_below = 96.0F;
inline constexpr float weather_cover_height = 192.0F;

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

[[nodiscard]] GpuPaletteEntry
make_gpu_palette_entry(const Material& material) noexcept;

inline constexpr std::uint32_t default_history_limit = 32;

struct FrameHistory {
    Mat4 view_projection{identity()};
    Vec3 camera_position{};
    std::uint32_t frame_index{};
    std::uint32_t history_limit{default_history_limit};
    float auto_exposure{};
    Vec3 cloud_offset{};
    Vec3 cloud_motion{};
    bool cloud_history_valid{};
    float weather_time{};
    Vec3 weather_drift{};
};

inline constexpr std::uint32_t light_tile_size = 8;
inline constexpr std::uint32_t ambient_occlusion_rays = 2;

[[nodiscard]] Vec3 sky_ambient(const RenderEnvironment& environment) noexcept;
[[nodiscard]] Vec3 ambient_radiance(const RenderFrame& frame) noexcept;
[[nodiscard]] float auto_exposure_factor(const RenderEnvironment& environment,
                                         const FrameHistory& history) noexcept;
[[nodiscard]] Vec3 advance_cloud_offset(Vec3 offset,
                                        const RenderFrame& frame) noexcept;
[[nodiscard]] Vec2 cloud_shadow_origin(const RenderFrame& frame) noexcept;
[[nodiscard]] float weather_cover_extent(const RenderFrame& frame) noexcept;
[[nodiscard]] Vec2 weather_cover_origin(const RenderFrame& frame) noexcept;
[[nodiscard]] float weather_cover_base(const RenderFrame& frame) noexcept;
[[nodiscard]] float advance_weather_time(float time,
                                         const RenderFrame& frame) noexcept;
[[nodiscard]] Vec3 advance_weather_drift(Vec3 drift,
                                         const RenderFrame& frame) noexcept;
[[nodiscard]] std::uint32_t weather_flags(const RenderFrame& frame) noexcept;

[[nodiscard]] std::uint32_t
precipitation_drops(const Precipitation& precipitation) noexcept;
[[nodiscard]] Mat4
jittered_view_projection(const RenderFrame& frame,
                         const FrameHistory& history) noexcept;
struct ExposureSample {
    float average_log_luminance{};
    float delta_seconds{};
};

[[nodiscard]] float adapt_exposure(float current, const ExposureSample& sample,
                                   const AutoExposure& settings) noexcept;
[[nodiscard]] FrameUniforms
make_frame_uniforms(const RenderFrame& frame, const FrameHistory& history,
                    std::uint32_t grid_count) noexcept;
[[nodiscard]] GpuLight make_gpu_light(const RenderLight& light) noexcept;

} // namespace voxel
