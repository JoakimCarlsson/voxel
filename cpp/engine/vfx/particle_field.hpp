#pragma once

#include <cmath>
#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/particles.hpp>

namespace voxel {

inline constexpr float particle_field_clock_wrap = 4096.0F;
inline constexpr float particle_field_travel_cycles = 1024.0F;
inline constexpr float particle_field_speed_steps = 1024.0F;
inline constexpr float particle_field_sway_ratio = 0.77F;
inline constexpr float particle_impact_duty = 0.25F;
inline constexpr float particle_impact_lift = 0.01F;
inline constexpr float particle_no_cover = -1.0e6F;
inline constexpr std::uint32_t particle_impact_max_count = 65536;
inline constexpr float particle_field_two_pi = 6.28318530718F;

inline constexpr std::uint32_t field_salt_position = 1;
inline constexpr std::uint32_t field_salt_speed = 4;
inline constexpr std::uint32_t field_salt_size = 5;
inline constexpr std::uint32_t field_salt_sway = 6;
inline constexpr std::uint32_t field_salt_twinkle = 7;
inline constexpr std::uint32_t field_salt_color = 8;
inline constexpr std::uint32_t field_salt_impact = 16;

/** Per-frame inputs for evaluating a particle field: the viewer-centered box,
 * the seed and the advanced field state. */
struct ParticleFieldFrame {
    Vec3 center{};
    std::uint32_t seed{};
    ParticleFieldState state{};
};

/** The splash of one impact candidate: whether it is active, where it lands and
 * how far through its life it is. */
struct ParticleImpact {
    bool active{};
    Vec3 position{};
    float progress{};
};

[[nodiscard]] constexpr std::uint32_t
/** @brief Mixes the bits of @p value into a well-distributed 32-bit hash. */
particle_field_hash(std::uint32_t value) noexcept {
    value ^= value >> 16U;
    value *= 0x7feb352dU;
    value ^= value >> 15U;
    value *= 0x846ca68bU;
    value ^= value >> 16U;
    return value;
}

/** @brief Returns a deterministic value in [0, 1) for a particle, from @p seed,
 * @p index and @p salt. */
[[nodiscard]] constexpr float particle_field_unit(std::uint32_t seed,
                                                  std::uint32_t index,
                                                  std::uint32_t salt) noexcept {
    const std::uint32_t mixed =
        (index * 0x9e3779b1U) + (salt * 0x85ebca6bU) + (seed * 0x27d4eb2fU);
    return static_cast<float>(particle_field_hash(mixed) >> 8U) / 16777216.0F;
}

/** @brief Returns three independent unit values for a particle, using salts @p
 * salt to @p salt + 2. */
[[nodiscard]] constexpr Vec3 particle_field_unit3(std::uint32_t seed,
                                                  std::uint32_t index,
                                                  std::uint32_t salt) noexcept {
    return Vec3{particle_field_unit(seed, index, salt),
                particle_field_unit(seed, index, salt + 1U),
                particle_field_unit(seed, index, salt + 2U)};
}

/** @brief Returns the per-particle speed multiplier around 1, spread by the
 * field's speed randomness and quantised to fixed steps. */
[[nodiscard]] float particle_field_speed_factor(const ParticleField& field,
                                                std::uint32_t seed,
                                                std::uint32_t index) noexcept;
/** @brief Returns a particle's velocity: the field velocity scaled by its speed
 * factor plus @p wind. */
[[nodiscard]] Vec3 particle_field_velocity(const ParticleField& field,
                                           Vec3 wind, std::uint32_t seed,
                                           std::uint32_t index) noexcept;
/** @brief Returns a particle's world position, its path through the field
 * wrapped to the box nearest the frame center. */
[[nodiscard]] Vec3 particle_field_position(const ParticleField& field,
                                           const ParticleFieldFrame& frame,
                                           std::uint32_t index) noexcept;
/** @brief Returns a fade in [0, 1] that falls to zero toward the box edges at
 * @p offset from the center. */
[[nodiscard]] float particle_field_edge_fade(const ParticleField& field,
                                             Vec3 offset) noexcept;
/** @brief Returns a fade in [0, 1] that rises with @p distance from the camera
 * between the near-fade start and end. */
[[nodiscard]] float particle_field_near_fade(const ParticleField& field,
                                             float distance) noexcept;
/** @brief Advances travel, wind drift, sway phases and the clock of @p state by
 * @p seconds. */
void advance_particle_field(const ParticleField& field, Vec3 wind,
                            float seconds, ParticleFieldState& state) noexcept;
/** @brief Returns how many impact candidates to evaluate for @p drops, zero
 * unless the field stops at cover and has an impact ratio. */
[[nodiscard]] std::uint32_t particle_impact_count(const ParticleField& field,
                                                  std::uint32_t drops) noexcept;

/** @brief Returns the smoothstep of @p value between @p from and @p to, a step
 * when they are equal. */
[[nodiscard]] constexpr float particle_field_smoothstep(float from, float to,
                                                        float value) noexcept {
    const float t =
        to > from ? (value - from) / (to - from) : (value < from ? 0.0F : 1.0F);
    const float clamped = t < 0.0F ? 0.0F : (t > 1.0F ? 1.0F : t);
    return clamped * clamped * (3.0F - (2.0F * clamped));
}

/**
 * Finds where and how far along its life the splash of one impact candidate
 * is, from the field's clock and the height of the cover at the landing
 * column alone. cover_height is called with the world x and z and returns
 * particle_no_cover where nothing stands in the column.
 */
template <class CoverHeight>
[[nodiscard]] ParticleImpact
particle_field_impact(const ParticleField& field,
                      const ParticleFieldFrame& frame, float lifetime,
                      std::uint32_t candidate, CoverHeight&& cover_height) {
    ParticleImpact impact{};
    const float period =
        (lifetime / particle_impact_duty) *
        (0.75F + (0.5F * particle_field_unit(frame.seed, candidate,
                                             field_salt_impact)));
    const float cycles =
        std::max(std::round(particle_field_clock_wrap / period), 1.0F);
    const float duty =
        std::min(lifetime * cycles / particle_field_clock_wrap, 1.0F);
    const float turns =
        ((frame.state.clock / particle_field_clock_wrap) * cycles) +
        particle_field_unit(frame.seed, candidate, field_salt_impact + 1U);
    const float whole = std::floor(turns);
    const float within = turns - whole;
    if (within >= duty) {
        return impact;
    }
    const auto cycle = static_cast<std::uint32_t>(std::fmod(whole, cycles));
    const std::uint32_t site = candidate ^ (cycle * 0x632be5abU);
    const Vec3 unit =
        particle_field_unit3(frame.seed, site, field_salt_impact + 2U);
    const Vec3 lattice{unit.x * field.extents.x, 0.0F,
                       unit.z * field.extents.z};
    const float x =
        lattice.x + (field.extents.x * std::round((frame.center.x - lattice.x) /
                                                  field.extents.x));
    const float z =
        lattice.z + (field.extents.z * std::round((frame.center.z - lattice.z) /
                                                  field.extents.z));
    const float ground = cover_height(x, z);
    if (ground <= particle_no_cover) {
        return impact;
    }
    const float y = ground + particle_impact_lift;
    if (std::abs(y - frame.center.y) > field.extents.y * 0.5F) {
        return impact;
    }
    impact.active = true;
    impact.position = Vec3{x, y, z};
    impact.progress = within / duty;
    return impact;
}

} // namespace voxel
