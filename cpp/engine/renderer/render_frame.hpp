#pragma once

#include <array>
#include <cstdint>
#include <memory>
#include <optional>
#include <vector>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/particles.hpp>
#include <voxel/voxel_grid.hpp>
#include <voxel/weather.hpp>
#include <voxel/world_volume.hpp>

namespace voxel {

/** Size of a render target in pixels. */
struct Extent {
    std::uint32_t width{};
    std::uint32_t height{};
};

/** Camera pose, projection and clip data captured for one frame. */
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

/** Kinds of light the renderer shades. */
enum class LightKind : std::uint8_t { Directional, Point, Spot };

/** A light's pose, color and shadowing flags for one frame. */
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
    Vec3 transmittance{1.0F, 1.0F, 1.0F};
    bool shadow{};
    bool casts_cloud_shadow{};
    bool cloud_shadow{};
    bool lights_scene{};
    bool in_sky{};
};

/** Sky, ambient, fog, cloud, exposure and post-processing settings for one
 * frame. */
struct RenderEnvironment {
    BackgroundMode background_mode{};
    Color background{};
    Color ambient{};
    float ambient_energy{};
    AmbientSource ambient_source{};
    SkyModel sky_model{};
    Color sky_top{};
    Color sky_horizon{};
    Color sky_ground{};
    float sky_energy{};
    float sky_haze{};
    float star_energy{};
    Vec3 star_axis{};
    float star_rotation{};
    bool ao_enabled{};
    float ao_distance{};
    float ao_intensity{};
    bool soft_shadows_enabled{};
    float shadow_softness{};
    bool taa_enabled{};
    float taa_history_weight{};
    bool bloom_enabled{};
    float bloom_threshold{};
    float bloom_intensity{};
    float exposure{};
    ExposureMode exposure_mode{};
    AutoExposure auto_exposure{};
    Tonemapper tonemapper{};
    Fog fog{};
    Clouds clouds{};
    Atmosphere atmosphere{};
    std::shared_ptr<const Image> cloud_weather_map;
};

/** A voxel grid and its handle, referenced by pointer into scene storage. */
struct RenderGrid {
    VoxelGridHandle handle{};
    const VoxelGrid* grid{};
};

/** Placement and dimensions of the optional world cell volume. */
struct RenderWorldVolume {
    bool enabled{};
    Vec3 origin{};
    WorldVolumeDims dims{};
};

/** Shared appearance and shading settings for a set of particles. */
struct RenderParticleStyle {
    ParticleSprite sprite{};
    ParticleBillboard billboard{};
    ParticleShading shading{};
    ParticleBlend blend{};
    ParticleLayer layer{};
    float size{};
    float energy{1.0F};
    float emission{};
    float velocity_stretch{};
    float soft_distance{};
    float density{};
    float ambient_share{};
    float scatter_anisotropy{};
    float scatter_floor{};
    bool self_shadow{};
    bool receive_shadows{};
    bool cast_shadows{};
};

/** One particle's state for a frame, referencing a style by index. */
struct RenderParticle {
    Vec3 position{};
    float size{};
    Vec3 velocity{};
    float angle{};
    Color color{};
    float alpha{1.0F};
    std::uint32_t style{};
    std::uint32_t seed{};
    float age{};
};

/** Sub-particle burst spawned on impact, with its lifetime curves. */
struct RenderParticleImpact {
    std::uint32_t count{};
    RenderParticleStyle style{};
    float lifetime{};
    float size{};
    float scale_minimum{1.0F};
    float scale_maximum{1.0F};
    std::array<Color, particle_impact_samples> color{};
    std::array<float, particle_impact_samples> alpha{};
    std::array<float, particle_impact_samples> scale{};
};

/** A stateless field of particles around a center, with palette and impact
 * settings. */
struct RenderParticleField {
    ParticleField field{};
    RenderParticleStyle style{};
    Vec3 center{};
    Vec3 wind{};
    Color color{};
    std::uint32_t seed{};
    std::uint32_t count{};
    ParticleFieldState state{};
    std::array<Color, particle_field_ramp_samples> palette{};
    std::array<float, particle_field_ramp_samples> palette_alpha{};
    RenderParticleImpact impact{};
};

/** Per-frame snapshot of everything the renderer draws; points into scene
 * storage rather than copying it. */
struct RenderFrame {
    std::optional<RenderCamera> camera;
    RenderWorldVolume world_volume{};
    std::vector<RenderLight> lights;
    RenderEnvironment environment{};
    Weather weather{};
    std::vector<RenderGrid> grids;
    std::vector<RenderParticleStyle> particle_styles;
    std::vector<RenderParticle> particles;
    std::vector<RenderParticleField> particle_fields;
    Extent extent{};
    float delta_seconds{};
};

} // namespace voxel
