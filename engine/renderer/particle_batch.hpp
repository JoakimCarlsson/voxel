#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t particle_render_limit = 131072;
inline constexpr std::uint32_t particle_quad_vertices = 6;
inline constexpr std::uint32_t particle_volume_max_dim = 32;
inline constexpr float particle_volume_min_cell = 0.05F;
inline constexpr std::uint32_t particle_style_self_shadow = 1U;
inline constexpr std::uint32_t particle_style_receive_shadows = 2U;

/** GPU layout of one particle; matches the particle shaders. */
struct alignas(16) GpuParticle {
    Vec3 position{};
    float size{};
    Vec3 velocity{};
    float angle{};
    Color color{};
    float alpha{};
    std::uint32_t style{};
    std::uint32_t seed{};
    float age{};
    std::uint32_t pad{};
};

static_assert(sizeof(GpuParticle) == 64);
static_assert(offsetof(GpuParticle, size) == 12);
static_assert(offsetof(GpuParticle, velocity) == 16);
static_assert(offsetof(GpuParticle, angle) == 28);
static_assert(offsetof(GpuParticle, color) == 32);
static_assert(offsetof(GpuParticle, alpha) == 44);
static_assert(offsetof(GpuParticle, style) == 48);
static_assert(offsetof(GpuParticle, seed) == 52);
static_assert(offsetof(GpuParticle, age) == 56);

/** GPU layout of a particle style; matches the particle shaders. */
struct alignas(16) GpuParticleStyle {
    std::uint32_t sprite{};
    std::uint32_t billboard{};
    std::uint32_t shading{};
    std::uint32_t blend{};
    float energy{};
    float emission{};
    float velocity_stretch{};
    float soft_distance{};
    float density{};
    std::uint32_t flags{};
    float ambient_share{};
    float scatter_anisotropy{};
    float scatter_floor{};
    std::array<float, 3> pad{};
};

static_assert(sizeof(GpuParticleStyle) == 64);
static_assert(offsetof(GpuParticleStyle, energy) == 16);
static_assert(offsetof(GpuParticleStyle, density) == 32);
static_assert(offsetof(GpuParticleStyle, flags) == 36);
static_assert(offsetof(GpuParticleStyle, ambient_share) == 40);

/** GPU layout of per-particle lighting as four-wide red, green and blue rows.
 */
struct alignas(16) GpuParticleLighting {
    std::array<float, 4> red{};
    std::array<float, 4> green{};
    std::array<float, 4> blue{};
};

static_assert(sizeof(GpuParticleLighting) == 48);

/** GPU layout of a particle field with its palette and impact settings; matches
 * the particle shaders. */
struct alignas(16) GpuParticleField {
    Vec3 center{};
    std::uint32_t seed{};
    Vec3 extents{};
    std::uint32_t count{};
    Vec3 velocity{};
    float speed_random{};
    Vec3 travel{};
    float size_random{};
    Vec3 drift{};
    float size{};
    Vec3 wind{};
    float stretch{};
    Vec3 sway{};
    float alpha{};
    Vec3 color{};
    float energy{};
    Vec3 phase{};
    float twinkle{};
    float edge_fade{};
    float near_start{};
    float near_end{};
    float minimum_pixels{};
    std::uint32_t sprite{};
    std::uint32_t billboard{};
    std::uint32_t flags{};
    float emission{};
    float ambient_share{};
    float anisotropy{};
    float scatter_floor{};
    float clock{};
    std::uint32_t impact_count{};
    float impact_lifetime{};
    float impact_size{};
    float impact_scale_minimum{};
    float impact_scale_maximum{};
    std::uint32_t impact_sprite{};
    std::uint32_t impact_billboard{};
    std::uint32_t impact_flags{};
    float impact_energy{};
    float impact_emission{};
    float impact_ambient_share{};
    float impact_anisotropy{};
    float impact_scatter_floor{};
    std::array<float, 3> pad{};
    std::array<std::array<float, 4>, particle_field_ramp_samples> palette{};
    std::array<std::array<float, 4>, particle_impact_samples> impact_color{};
    std::array<std::array<float, 4>, particle_impact_samples / 4>
        impact_scale{};
};

static_assert(sizeof(GpuParticleField) == 672);
static_assert(offsetof(GpuParticleField, extents) == 16);
static_assert(offsetof(GpuParticleField, phase) == 128);
static_assert(offsetof(GpuParticleField, edge_fade) == 144);
static_assert(offsetof(GpuParticleField, sprite) == 160);
static_assert(offsetof(GpuParticleField, ambient_share) == 176);
static_assert(offsetof(GpuParticleField, impact_count) == 192);
static_assert(offsetof(GpuParticleField, impact_scale_maximum) == 208);
static_assert(offsetof(GpuParticleField, impact_energy) == 224);
static_assert(offsetof(GpuParticleField, impact_scatter_floor) == 240);
static_assert(offsetof(GpuParticleField, palette) == 256);
static_assert(offsetof(GpuParticleField, impact_color) == 512);
static_assert(offsetof(GpuParticleField, impact_scale) == 640);

inline constexpr std::uint32_t particle_field_flag_additive = 1U;
inline constexpr std::uint32_t particle_field_flag_cover_stop = 2U;
inline constexpr std::uint32_t particle_field_flag_analytic = 4U;
inline constexpr std::uint32_t particle_layer_count = 2;

/** Push constants for the particle passes. */
struct ParticlePush {
    std::uint32_t count{};
    std::array<std::uint32_t, 3> pad{};
};

static_assert(sizeof(ParticlePush) == 16);

/** Coarse density grid splatted from volumetric particles, used for shadowing.
 */
struct ParticleVolume {
    Vec3 origin{};
    float cell_size{};
    std::array<std::uint32_t, 3> dims{};
    std::vector<float> density;
    bool casts_shadows{};

    /** @brief Returns true when the volume holds no density cells. */
    [[nodiscard]] bool empty() const noexcept {
        return density.empty();
    }
};

/** One draw of a particle field's drops or impacts, in vertices. */
struct ParticleFieldDraw {
    std::uint32_t field{};
    std::uint32_t vertices{};
};

/** The slice of sorted particles and the field draws belonging to one layer. */
struct ParticleLayerBatch {
    std::uint32_t first{};
    std::uint32_t count{};
    std::vector<ParticleFieldDraw> drops;
    std::vector<ParticleFieldDraw> impacts;

    /** @brief Returns true when the layer has no particles and no field draws.
     */
    [[nodiscard]] bool empty() const noexcept {
        return count == 0 && drops.empty() && impacts.empty();
    }
};

/** Sorted GPU particles, styles, fields and density volume built from a frame.
 */
struct ParticleBatch {
    std::vector<GpuParticle> particles;
    std::vector<GpuParticleStyle> styles;
    std::vector<GpuParticleField> fields;
    std::array<ParticleLayerBatch, particle_layer_count> layers;
    ParticleVolume volume;

    /** @brief Returns the batch for the given layer. */
    [[nodiscard]] ParticleLayerBatch& layer(ParticleLayer which) noexcept {
        return layers[static_cast<std::size_t>(which)];
    }
    /** @brief Returns the batch for the given layer. */
    [[nodiscard]] const ParticleLayerBatch&
    layer(ParticleLayer which) const noexcept {
        return layers[static_cast<std::size_t>(which)];
    }
};

/** @brief Converts a render style to its GPU layout, packing the shadow flags.
 */
[[nodiscard]] GpuParticleStyle
make_gpu_particle_style(const RenderParticleStyle& style) noexcept;
/** @brief Converts a particle field, its palette and its optional impact burst
 * to the GPU layout. */
[[nodiscard]] GpuParticleField
make_gpu_particle_field(const RenderParticleField& source) noexcept;
/** @brief Rebuilds the density volume from the frame's shadow-casting
 * volumetric particles; leaves it empty when there are none. */
void build_particle_volume(const RenderFrame& frame, ParticleVolume& volume);
/** @brief Rebuilds the batch from the frame: field draws per layer, styles,
 * particles sorted far to near and capped at the render limit, then the density
 * volume. Leaves the batch empty without a camera. */
void build_particle_batch(const RenderFrame& frame, ParticleBatch& batch);
/** @brief Returns push constants holding the batch's particle count. */
[[nodiscard]] ParticlePush
make_particle_push(const ParticleBatch& batch) noexcept;

} // namespace voxel
