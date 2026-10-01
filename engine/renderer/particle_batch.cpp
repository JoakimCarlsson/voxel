#include "renderer/particle_batch.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

namespace voxel {
namespace {

/** @brief Returns true for volumetric styles that self-shadow or cast shadows
 * and have positive density. */
[[nodiscard]] bool casts_volume(const RenderParticleStyle& style) noexcept {
    return style.shading == ParticleShading::Volumetric &&
           (style.self_shadow || style.cast_shadows) && style.density > 0.0F;
}

/** @brief Returns the cell count needed to span the extent, clamped to the
 * volume's maximum dimension. */
[[nodiscard]] std::uint32_t cells_along(float extent, float cell) noexcept {
    return std::clamp(static_cast<std::uint32_t>(std::ceil(extent / cell)) + 1U,
                      1U, particle_volume_max_dim);
}

/** @brief Adds a particle's squared-falloff density contribution to the cells
 * within its radius. */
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

/** @brief Maps a sprite to the field shader's shape index; unlisted sprites use
 * zero. */
[[nodiscard]] std::uint32_t field_shape(ParticleSprite sprite) noexcept {
    switch (sprite) {
    case ParticleSprite::Disc:
        return 1U;
    case ParticleSprite::Streak:
        return 2U;
    case ParticleSprite::Ring:
        return 3U;
    case ParticleSprite::Soft:
    case ParticleSprite::Smoke:
    case ParticleSprite::Cube:
        break;
    }
    return 0U;
}

/** @brief Builds the field flag bits for additive blending, cover stopping and
 * analytic shading. */
[[nodiscard]] std::uint32_t field_style_flags(const RenderParticleStyle& style,
                                              bool cover_stop) noexcept {
    return (style.blend == ParticleBlend::Additive
                ? particle_field_flag_additive
                : 0U) |
           (cover_stop ? particle_field_flag_cover_stop : 0U) |
           (style.shading != ParticleShading::Unlit
                ? particle_field_flag_analytic
                : 0U);
}

/** @brief Packs a color and alpha into a four-float row. */
[[nodiscard]] std::array<float, 4> row(Color color, float alpha) noexcept {
    return {color.r, color.g, color.b, alpha};
}

} // namespace

GpuParticleField
make_gpu_particle_field(const RenderParticleField& source) noexcept {
    const ParticleField& field = source.field;
    const RenderParticleStyle& style = source.style;
    GpuParticleField out{};
    out.center = source.center;
    out.seed = source.seed;
    out.extents = field.extents;
    out.count = source.count;
    out.velocity = field.velocity;
    out.speed_random = field.speed_random;
    out.travel = source.state.travel;
    out.size_random = field.size_random;
    out.drift = source.state.drift;
    out.size = style.size;
    out.wind = source.wind;
    out.stretch = style.billboard == ParticleBillboard::Velocity
                      ? style.velocity_stretch
                      : 0.0F;
    out.sway = field.sway;
    out.alpha = field.alpha;
    out.color = Vec3{source.color.r, source.color.g, source.color.b};
    out.energy = style.energy;
    out.phase = source.state.phase;
    out.twinkle = field.twinkle;
    out.edge_fade = field.edge_fade;
    out.near_start = field.near_fade_start;
    out.near_end = field.near_fade_end;
    out.minimum_pixels = field.minimum_pixels;
    out.sprite = field_shape(style.sprite);
    out.billboard = static_cast<std::uint32_t>(style.billboard);
    out.flags =
        field_style_flags(style, field.cover == ParticleFieldCover::Stop);
    out.emission = style.emission;
    out.ambient_share = style.ambient_share;
    out.anisotropy = style.scatter_anisotropy;
    out.scatter_floor = style.scatter_floor;
    out.clock = source.state.clock;
    for (std::size_t sample = 0; sample < particle_field_ramp_samples;
         ++sample) {
        out.palette[sample] =
            row(source.palette[sample], source.palette_alpha[sample]);
    }
    const RenderParticleImpact& impact = source.impact;
    if (impact.count > 0) {
        out.impact_count = impact.count;
        out.impact_lifetime = impact.lifetime;
        out.impact_size = impact.size;
        out.impact_scale_minimum = impact.scale_minimum;
        out.impact_scale_maximum = impact.scale_maximum;
        out.impact_sprite = field_shape(impact.style.sprite);
        out.impact_billboard =
            static_cast<std::uint32_t>(impact.style.billboard);
        out.impact_flags = field_style_flags(impact.style, false);
        out.impact_energy = impact.style.energy;
        out.impact_emission = impact.style.emission;
        out.impact_ambient_share = impact.style.ambient_share;
        out.impact_anisotropy = impact.style.scatter_anisotropy;
        out.impact_scatter_floor = impact.style.scatter_floor;
        for (std::size_t sample = 0; sample < particle_impact_samples;
             ++sample) {
            out.impact_color[sample] =
                row(impact.color[sample], impact.alpha[sample]);
            out.impact_scale[sample / 4][sample % 4] = impact.scale[sample];
        }
    }
    return out;
}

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
    result.ambient_share = style.ambient_share;
    result.scatter_anisotropy = style.scatter_anisotropy;
    result.scatter_floor = style.scatter_floor;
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
    batch.fields.clear();
    for (ParticleLayerBatch& layer : batch.layers) {
        layer = ParticleLayerBatch{};
    }
    if (!frame.camera.has_value() ||
        (frame.particles.empty() && frame.particle_fields.empty())) {
        batch.volume.density.clear();
        batch.volume.dims = {};
        batch.volume.casts_shadows = false;
        return;
    }
    for (const RenderParticleField& field : frame.particle_fields) {
        const auto index = static_cast<std::uint32_t>(batch.fields.size());
        batch.fields.push_back(make_gpu_particle_field(field));
        batch.layer(field.style.layer)
            .drops.push_back(
                ParticleFieldDraw{index, field.count * particle_quad_vertices});
        if (field.impact.count > 0) {
            batch.layer(field.impact.style.layer)
                .impacts.push_back(ParticleFieldDraw{
                    index, field.impact.count * particle_quad_vertices});
        }
    }
    if (frame.particles.empty()) {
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
    const auto kept = order.begin() + static_cast<std::ptrdiff_t>(skipped);
    const auto split =
        std::stable_partition(kept, order.end(), [&frame](const auto& entry) {
            return frame.particle_styles[frame.particles[entry.second].style]
                       .layer == ParticleLayer::Scene;
        });
    batch.layer(ParticleLayer::Scene).count =
        static_cast<std::uint32_t>(split - kept);
    batch.layer(ParticleLayer::Sharp).first =
        batch.layer(ParticleLayer::Scene).count;
    batch.layer(ParticleLayer::Sharp).count =
        static_cast<std::uint32_t>(order.end() - split);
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
