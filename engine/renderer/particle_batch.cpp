#include "renderer/particle_batch.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

namespace voxel {
namespace {

[[nodiscard]] bool casts_volume(const RenderParticleStyle& style) noexcept {
    return style.shading == ParticleShading::Volumetric &&
           (style.self_shadow || style.cast_shadows) && style.density > 0.0F;
}

[[nodiscard]] std::uint32_t cells_along(float extent, float cell) noexcept {
    return std::clamp(static_cast<std::uint32_t>(std::ceil(extent / cell)) + 1U,
                      1U, particle_volume_max_dim);
}

void splat(ParticleVolume& volume, const RenderParticle& particle,
           float strength) {
    const float radius = particle.size * 0.5F;
    if (radius <= 0.0F || strength <= 0.0F) {
        return;
    }
    const float inverse_cell = 1.0F / volume.cell_size;
    const Vec3 local = (particle.position - volume.origin) * inverse_cell;
    const float reach = radius * inverse_cell;
    const std::array<float, 3> centre{local.x, local.y, local.z};
    std::array<std::int32_t, 3> low{};
    std::array<std::int32_t, 3> high{};
    for (std::size_t axis = 0; axis < 3; ++axis) {
        const auto last = static_cast<std::int32_t>(volume.dims[axis]) - 1;
        low[axis] = std::clamp(
            static_cast<std::int32_t>(std::floor(centre[axis] - reach)), 0,
            last);
        high[axis] = std::clamp(
            static_cast<std::int32_t>(std::ceil(centre[axis] + reach)), 0,
            last);
    }
    const float inverse_reach_squared = 1.0F / (reach * reach);
    for (std::int32_t z = low[2]; z <= high[2]; ++z) {
        for (std::int32_t y = low[1]; y <= high[1]; ++y) {
            for (std::int32_t x = low[0]; x <= high[0]; ++x) {
                const float dx = static_cast<float>(x) - centre[0];
                const float dy = static_cast<float>(y) - centre[1];
                const float dz = static_cast<float>(z) - centre[2];
                const float falloff =
                    1.0F - (((dx * dx) + (dy * dy) + (dz * dz)) *
                            inverse_reach_squared);
                if (falloff <= 0.0F) {
                    continue;
                }
                const std::size_t index =
                    static_cast<std::size_t>(x) +
                    (static_cast<std::size_t>(volume.dims[0]) *
                     (static_cast<std::size_t>(y) +
                      (static_cast<std::size_t>(volume.dims[1]) *
                       static_cast<std::size_t>(z))));
                volume.density[index] += strength * falloff * falloff;
            }
        }
    }
}

} // namespace

GpuParticleStyle
make_gpu_particle_style(const RenderParticleStyle& style) noexcept {
    GpuParticleStyle result{};
    result.sprite = static_cast<std::uint32_t>(style.sprite);
    result.billboard = static_cast<std::uint32_t>(style.billboard);
    result.shading = static_cast<std::uint32_t>(style.shading);
    result.blend = static_cast<std::uint32_t>(style.blend);
    result.energy = style.energy;
    result.emission = style.emission;
    result.velocity_stretch = style.velocity_stretch;
    result.soft_distance = style.soft_distance;
    result.density = style.density;
    result.flags =
        (style.self_shadow ? particle_style_self_shadow : 0U) |
        (style.receive_shadows ? particle_style_receive_shadows : 0U);
    return result;
}

void build_particle_volume(const RenderFrame& frame, ParticleVolume& volume) {
    volume.density.clear();
    volume.dims = {};
    volume.cell_size = 0.0F;
    volume.casts_shadows = false;
    bool found = false;
    Aabb bounds{};
    for (const RenderParticle& particle : frame.particles) {
        if (particle.style >= frame.particle_styles.size() ||
            !casts_volume(frame.particle_styles[particle.style])) {
            continue;
        }
        const float radius = particle.size * 0.5F;
        const Aabb box{particle.position - Vec3{radius, radius, radius},
                       particle.position + Vec3{radius, radius, radius}};
        bounds = found ? merge(bounds, box) : box;
        found = true;
    }
    if (!found) {
        return;
    }
    const Vec3 extent = bounds.max - bounds.min;
    const float longest = std::max({extent.x, extent.y, extent.z});
    const float cell =
        std::max(longest / static_cast<float>(particle_volume_max_dim - 1U),
                 particle_volume_min_cell);
    volume.cell_size = cell;
    volume.origin = bounds.min;
    volume.dims = {cells_along(extent.x, cell), cells_along(extent.y, cell),
                   cells_along(extent.z, cell)};
    volume.density.assign(static_cast<std::size_t>(volume.dims[0]) *
                              volume.dims[1] * volume.dims[2],
                          0.0F);
    for (const RenderParticle& particle : frame.particles) {
        if (particle.style >= frame.particle_styles.size()) {
            continue;
        }
        const RenderParticleStyle& style =
            frame.particle_styles[particle.style];
        if (casts_volume(style)) {
            splat(volume, particle, particle.alpha * style.density);
            volume.casts_shadows = volume.casts_shadows || style.cast_shadows;
        }
    }
}

void build_particle_batch(const RenderFrame& frame, ParticleBatch& batch) {
    batch.particles.clear();
    batch.styles.clear();
    if (!frame.camera.has_value() || frame.particles.empty()) {
        batch.volume.density.clear();
        batch.volume.dims = {};
        batch.volume.casts_shadows = false;
        return;
    }
    batch.styles.reserve(frame.particle_styles.size());
    for (const RenderParticleStyle& style : frame.particle_styles) {
        batch.styles.push_back(make_gpu_particle_style(style));
    }
    const RenderCamera& camera = *frame.camera;
    std::vector<std::pair<float, std::uint32_t>> order;
    order.reserve(frame.particles.size());
    for (std::uint32_t index = 0; index < frame.particles.size(); ++index) {
        const Vec3 offset = frame.particles[index].position - camera.position;
        const float depth = camera.orthographic ? dot(offset, camera.forward)
                                                : dot(offset, offset);
        order.emplace_back(depth, index);
    }
    std::ranges::sort(
        order, [](const auto& a, const auto& b) { return a.first > b.first; });
    const std::size_t count =
        std::min<std::size_t>(order.size(), particle_render_limit);
    const std::size_t skipped = order.size() - count;
    batch.particles.reserve(count);
    for (std::size_t slot = skipped; slot < order.size(); ++slot) {
        const RenderParticle& particle = frame.particles[order[slot].second];
        GpuParticle out{};
        out.position = particle.position;
        out.size = particle.size;
        out.velocity = particle.velocity;
        out.angle = particle.angle;
        out.color = particle.color;
        out.alpha = particle.alpha;
        out.style = particle.style;
        out.seed = particle.seed;
        out.age = particle.age;
        batch.particles.push_back(out);
    }
    build_particle_volume(frame, batch.volume);
}

ParticlePush make_particle_push(const ParticleBatch& batch) noexcept {
    ParticlePush push{};
    push.count = static_cast<std::uint32_t>(batch.particles.size());
    return push;
}

} // namespace voxel
