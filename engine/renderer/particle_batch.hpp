#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t particle_render_limit = 131072;
inline constexpr std::uint32_t particle_volume_max_dim = 32;
inline constexpr float particle_volume_min_cell = 0.05F;
inline constexpr std::uint32_t particle_style_self_shadow = 1U;
inline constexpr std::uint32_t particle_style_receive_shadows = 2U;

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
    float pad0{};
    float pad1{};
};

static_assert(sizeof(GpuParticleStyle) == 48);
static_assert(offsetof(GpuParticleStyle, energy) == 16);
static_assert(offsetof(GpuParticleStyle, density) == 32);
static_assert(offsetof(GpuParticleStyle, flags) == 36);

struct alignas(16) GpuParticleLighting {
    std::array<float, 4> red{};
    std::array<float, 4> green{};
    std::array<float, 4> blue{};
};

static_assert(sizeof(GpuParticleLighting) == 48);

struct ParticlePush {
    Vec3 volume_origin{};
    float volume_cell{};
    std::array<std::uint32_t, 3> volume_dims{};
    std::uint32_t count{};
};

static_assert(sizeof(ParticlePush) == 32);
static_assert(offsetof(ParticlePush, volume_dims) == 16);
static_assert(offsetof(ParticlePush, count) == 28);

struct ParticleVolume {
    Vec3 origin{};
    float cell_size{};
    std::array<std::uint32_t, 3> dims{};
    std::vector<float> density;

    [[nodiscard]] bool empty() const noexcept {
        return density.empty();
    }
};

struct ParticleBatch {
    std::vector<GpuParticle> particles;
    std::vector<GpuParticleStyle> styles;
    ParticleVolume volume;
};

[[nodiscard]] GpuParticleStyle
make_gpu_particle_style(const RenderParticleStyle& style) noexcept;
void build_particle_volume(const RenderFrame& frame, ParticleVolume& volume);
void build_particle_batch(const RenderFrame& frame, ParticleBatch& batch);
[[nodiscard]] ParticlePush
make_particle_push(const ParticleBatch& batch) noexcept;

} // namespace voxel
