#include "vfx/particle_field.hpp"

#include <algorithm>

namespace voxel {
namespace {

/** @brief Returns @p value modulo @p period, keeping its sign. */
[[nodiscard]] float wrapped(float value, float period) noexcept {
    return std::fmod(value, period);
}

/** @brief Wraps an angle in radians into [0, two pi). */
[[nodiscard]] float wrap_turns(float value) noexcept {
    const float result = std::fmod(value, particle_field_two_pi);
    return result < 0.0F ? result + particle_field_two_pi : result;
}

} // namespace

float particle_field_speed_factor(const ParticleField& field,
                                  std::uint32_t seed,
                                  std::uint32_t index) noexcept {
    const float unit = particle_field_unit(seed, index, field_salt_speed);
    const float factor = 1.0F + (field.speed_random * ((2.0F * unit) - 1.0F));
    return std::round(factor * particle_field_speed_steps) /
           particle_field_speed_steps;
}

Vec3 particle_field_velocity(const ParticleField& field, Vec3 wind,
                             std::uint32_t seed, std::uint32_t index) noexcept {
    return (field.velocity * particle_field_speed_factor(field, seed, index)) +
           wind;
}

Vec3 particle_field_position(const ParticleField& field,
                             const ParticleFieldFrame& frame,
                             std::uint32_t index) noexcept {
    const Vec3 unit =
        particle_field_unit3(frame.seed, index, field_salt_position);
    const float speed = particle_field_speed_factor(field, frame.seed, index);
    const Vec3 phases =
        particle_field_unit3(frame.seed, index, field_salt_sway) *
        particle_field_two_pi;
    const ParticleFieldState& state = frame.state;
    const Vec3 sway{field.sway.x * std::sin(state.phase.x + phases.x),
                    field.sway.y * std::sin((2.0F * state.phase.x) + phases.y),
                    field.sway.z * std::cos(state.phase.y + phases.z)};
    const Vec3 box = field.extents;
    const Vec3 path{
        (unit.x * box.x) + (state.travel.x * speed) + state.drift.x + sway.x,
        (unit.y * box.y) + (state.travel.y * speed) + state.drift.y + sway.y,
        (unit.z * box.z) + (state.travel.z * speed) + state.drift.z + sway.z};
    return Vec3{
        path.x + (box.x * std::round((frame.center.x - path.x) / box.x)),
        path.y + (box.y * std::round((frame.center.y - path.y) / box.y)),
        path.z + (box.z * std::round((frame.center.z - path.z) / box.z))};
}

float particle_field_edge_fade(const ParticleField& field,
                               Vec3 offset) noexcept {
    const float reach =
        std::max({std::abs(offset.x) / (field.extents.x * 0.5F),
                  std::abs(offset.y) / (field.extents.y * 0.5F),
                  std::abs(offset.z) / (field.extents.z * 0.5F)});
    return 1.0F -
           particle_field_smoothstep(1.0F - field.edge_fade, 1.0F, reach);
}

float particle_field_near_fade(const ParticleField& field,
                               float distance) noexcept {
    return particle_field_smoothstep(field.near_fade_start, field.near_fade_end,
                                     distance);
}

void advance_particle_field(const ParticleField& field, Vec3 wind,
                            float seconds, ParticleFieldState& state) noexcept {
    const Vec3 box = field.extents;
    state.travel = Vec3{wrapped(state.travel.x + (field.velocity.x * seconds),
                                box.x * particle_field_travel_cycles),
                        wrapped(state.travel.y + (field.velocity.y * seconds),
                                box.y * particle_field_travel_cycles),
                        wrapped(state.travel.z + (field.velocity.z * seconds),
                                box.z * particle_field_travel_cycles)};
    state.drift = Vec3{wrapped(state.drift.x + (wind.x * seconds), box.x),
                       wrapped(state.drift.y + (wind.y * seconds), box.y),
                       wrapped(state.drift.z + (wind.z * seconds), box.z)};
    const float sway = particle_field_two_pi * field.sway_frequency * seconds;
    state.phase =
        Vec3{wrap_turns(state.phase.x + sway),
             wrap_turns(state.phase.y + (sway * particle_field_sway_ratio)),
             wrap_turns(state.phase.z + (particle_field_two_pi *
                                         field.twinkle_rate * seconds))};
    state.clock = wrapped(state.clock + seconds, particle_field_clock_wrap);
}

std::uint32_t particle_impact_count(const ParticleField& field,
                                    std::uint32_t drops) noexcept {
    if (field.cover != ParticleFieldCover::Stop ||
        !(field.impact_ratio > 0.0F) || drops == 0) {
        return 0;
    }
    const float wanted =
        std::ceil(static_cast<float>(drops) * field.impact_ratio);
    return static_cast<std::uint32_t>(
        std::min(wanted, static_cast<float>(particle_impact_max_count)));
}

} // namespace voxel
