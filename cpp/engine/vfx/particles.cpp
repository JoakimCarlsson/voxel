#include "core/profiling.hpp"
#include "core/slot_map.hpp"
#include "vfx/particle_field.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <numbers>
#include <optional>
#include <span>
#include <utility>
#include <vector>
#include <voxel/particles.hpp>

namespace voxel {
namespace {

constexpr float two_pi = 2.0F * std::numbers::pi_v<float>;
constexpr float minimum_lifetime = 1e-4F;
constexpr float contact_offset = 1e-3F;
constexpr float impact_speed = 0.05F;
constexpr float turbulence_reference_rate = 60.0F;
constexpr float wind_response = 2.0F;
constexpr std::uint32_t golden = 0x9E3779B9U;

/** Salts that decorrelate the per-particle random streams drawn from one seed.
 */
enum Salt : std::uint8_t {
    salt_lifetime = 1,
    salt_ratio,
    salt_initial_ramp,
    salt_phase,
    salt_shape_a,
    salt_shape_b,
    salt_shape_c,
    salt_direction_a,
    salt_direction_b,
    salt_turbulence_speed,
    salt_parameter_base = 32,
};

/** @brief Mixes the bits of @p value into a well-distributed 32-bit hash. */
[[nodiscard]] constexpr std::uint32_t mix_bits(std::uint32_t value) noexcept {
    value ^= value >> 16U;
    value *= 0x7FEB352DU;
    value ^= value >> 15U;
    value *= 0x846CA68BU;
    value ^= value >> 16U;
    return value;
}

/** @brief Returns a deterministic value in [0, 1) from @p seed and @p salt. */
[[nodiscard]] constexpr float unit_random(std::uint32_t seed,
                                          std::uint32_t salt) noexcept {
    return static_cast<float>(mix_bits(seed ^ mix_bits(salt + golden)) >> 8U) /
           16777216.0F;
}

/** @brief Linearly interpolates from @p a to @p b by @p t. */
[[nodiscard]] constexpr float mix_float(float a, float b, float t) noexcept {
    return a + ((b - a) * t);
}

/** @brief Picks the seeded random value between a parameter's minimum and
 * maximum. */
[[nodiscard]] float parameter_random(const ParticleParameter& parameter,
                                     std::uint32_t seed,
                                     ParticleParameterId id) noexcept {
    return mix_float(parameter.minimum, parameter.maximum,
                     unit_random(seed, salt_parameter_base +
                                           static_cast<std::uint32_t>(id)));
}

/** @brief Returns an effect parameter for a particle at life @p offset: its
 * seeded random value scaled by the parameter curve. */
[[nodiscard]] float parameter_value(const ParticleEffectAsset& effect,
                                    ParticleParameterId id, std::uint32_t seed,
                                    float offset) noexcept {
    const ParticleParameter& parameter = effect.parameter(id);
    return parameter_random(parameter, seed, id) *
           sample_particle_curve(parameter.curve, offset);
}

/** @brief Normalises @p value, or returns @p fallback when it is nearly zero.
 */
[[nodiscard]] Vec3 safe_normalize(Vec3 value, Vec3 fallback) noexcept {
    const float size = length(value);
    return size > 1e-6F ? value / size : fallback;
}

/** @brief Returns a seeded point inside or on the emission shape, in emitter
 * space. */
[[nodiscard]] Vec3 shape_point(const ParticleEmission& emission,
                               std::uint32_t seed) noexcept {
    const float a = unit_random(seed, salt_shape_a);
    const float b = unit_random(seed, salt_shape_b);
    const float c = unit_random(seed, salt_shape_c);
    switch (emission.shape) {
    case ParticleEmissionShape::Sphere:
    case ParticleEmissionShape::SphereSurface: {
        const float z = (a * 2.0F) - 1.0F;
        const float angle = b * two_pi;
        const float ring = std::sqrt(std::max(1.0F - (z * z), 0.0F));
        const Vec3 unit{ring * std::cos(angle), ring * std::sin(angle), z};
        const float radius = emission.shape == ParticleEmissionShape::Sphere
                                 ? emission.sphere_radius * std::cbrt(c)
                                 : emission.sphere_radius;
        return unit * radius;
    }
    case ParticleEmissionShape::Box:
        return Vec3{((a * 2.0F) - 1.0F) * emission.box_extents.x,
                    ((b * 2.0F) - 1.0F) * emission.box_extents.y,
                    ((c * 2.0F) - 1.0F) * emission.box_extents.z};
    case ParticleEmissionShape::Ring: {
        const Vec3 axis = safe_normalize(emission.ring_axis, world_up);
        const Vec3 helper = std::abs(axis.x) > 0.9F ? Vec3{0.0F, 1.0F, 0.0F}
                                                    : Vec3{1.0F, 0.0F, 0.0F};
        const Vec3 tangent = normalize(cross(helper, axis));
        const Vec3 bitangent = cross(axis, tangent);
        const float inner = std::clamp(
            emission.ring_inner_radius / std::max(emission.ring_radius, 1e-6F),
            0.0F, 1.0F);
        const float radius =
            emission.ring_radius * std::sqrt(mix_float(inner * inner, 1.0F, a));
        const float angle = b * two_pi;
        const float height = (c - 0.5F) * emission.ring_height;
        return (tangent * (std::cos(angle) * radius)) +
               (bitangent * (std::sin(angle) * radius)) + (axis * height);
    }
    case ParticleEmissionShape::Point:
        break;
    }
    return Vec3{};
}

/** @brief Returns a seeded unit launch direction within the effect's spread
 * cone around its direction. */
[[nodiscard]] Vec3 spread_direction(const ParticleEffectAsset& effect,
                                    std::uint32_t seed) noexcept {
    const float spread = radians(effect.spread_degrees);
    const float first =
        ((unit_random(seed, salt_direction_a) * 2.0F) - 1.0F) * spread;
    const float second = ((unit_random(seed, salt_direction_b) * 2.0F) - 1.0F) *
                         spread * (1.0F - effect.flatness);
    const Vec3 across{std::sin(first), 0.0F, std::cos(first)};
    Vec3 up{0.0F, std::sin(second), std::cos(second)};
    up.z = up.z / std::max(0.0001F, std::sqrt(std::abs(up.z)));
    const Vec3 local{across.x * up.z, up.y, across.z * up.z};
    const Vec3 forward = safe_normalize(effect.direction, world_up);
    Vec3 binormal = cross(world_up, forward);
    binormal = length(binormal) < 0.0001F ? Vec3{0.0F, 0.0F, 1.0F}
                                          : normalize(binormal);
    const Vec3 normal = cross(binormal, forward);
    return safe_normalize((binormal * local.x) + (normal * local.y) +
                              (forward * local.z),
                          forward);
}

/** @brief Rotates the hue of @p color by @p turns of a full circle. */
[[nodiscard]] Color rotate_hue(Color color, float turns) noexcept {
    if (turns == 0.0F) {
        return color;
    }
    const float angle = turns * two_pi;
    const float cosine = std::cos(angle);
    const float sine = std::sin(angle);
    constexpr float third = 1.0F / 3.0F;
    const float root = std::sqrt(third);
    const float shared = (1.0F - cosine) * third;
    const float a = cosine + shared;
    const float b = shared - (root * sine);
    const float c = shared + (root * sine);
    return Color{(color.r * a) + (color.g * b) + (color.b * c),
                 (color.r * c) + (color.g * a) + (color.b * b),
                 (color.r * b) + (color.g * c) + (color.b * a)};
}

/** A value noise sample and its analytic gradient. */
struct NoiseSample {
    float value{};
    Vec3 gradient{};
};

/** @brief Returns the hashed lattice value in [-1, 1) at an integer grid point.
 */
[[nodiscard]] float lattice(std::int32_t x, std::int32_t y, std::int32_t z,
                            std::uint32_t salt) noexcept {
    const std::uint32_t hashed =
        mix_bits((static_cast<std::uint32_t>(x) * 73856093U) ^
                 (static_cast<std::uint32_t>(y) * 19349663U) ^
                 (static_cast<std::uint32_t>(z) * 83492791U) ^ mix_bits(salt));
    return (static_cast<float>(hashed >> 8U) / 8388608.0F) - 1.0F;
}

/** @brief Samples smooth 3D value noise at @p point, returning its value and
 * gradient. */
[[nodiscard]] NoiseSample value_noise(Vec3 point, std::uint32_t salt) noexcept {
    const float fx = std::floor(point.x);
    const float fy = std::floor(point.y);
    const float fz = std::floor(point.z);
    const auto x = static_cast<std::int32_t>(fx);
    const auto y = static_cast<std::int32_t>(fy);
    const auto z = static_cast<std::int32_t>(fz);
    const Vec3 f{point.x - fx, point.y - fy, point.z - fz};
    const Vec3 u{f.x * f.x * (3.0F - (2.0F * f.x)),
                 f.y * f.y * (3.0F - (2.0F * f.y)),
                 f.z * f.z * (3.0F - (2.0F * f.z))};
    const Vec3 du{6.0F * f.x * (1.0F - f.x), 6.0F * f.y * (1.0F - f.y),
                  6.0F * f.z * (1.0F - f.z)};
    const float a = lattice(x, y, z, salt);
    const float b = lattice(x + 1, y, z, salt);
    const float c = lattice(x, y + 1, z, salt);
    const float d = lattice(x + 1, y + 1, z, salt);
    const float e = lattice(x, y, z + 1, salt);
    const float g = lattice(x + 1, y, z + 1, salt);
    const float h = lattice(x, y + 1, z + 1, salt);
    const float k = lattice(x + 1, y + 1, z + 1, salt);
    const float k1 = b - a;
    const float k2 = c - a;
    const float k3 = e - a;
    const float k4 = a - b - c + d;
    const float k5 = a - c - e + h;
    const float k6 = a - b - e + g;
    const float k7 = -a + b + c - d + e - g - h + k;
    NoiseSample sample;
    sample.value = a + (k1 * u.x) + (k2 * u.y) + (k3 * u.z) + (k4 * u.x * u.y) +
                   (k5 * u.y * u.z) + (k6 * u.z * u.x) + (k7 * u.x * u.y * u.z);
    sample.gradient =
        Vec3{du.x * (k1 + (k4 * u.y) + (k6 * u.z) + (k7 * u.y * u.z)),
             du.y * (k2 + (k5 * u.z) + (k4 * u.x) + (k7 * u.z * u.x)),
             du.z * (k3 + (k6 * u.x) + (k5 * u.y) + (k7 * u.x * u.y))};
    return sample;
}

/** @brief Returns a divergence-free vector from the curl of three noise fields
 * at @p point. */
[[nodiscard]] Vec3 curl_noise(Vec3 point) noexcept {
    const Vec3 first = value_noise(point, 1U).gradient;
    const Vec3 second = value_noise(point, 2U).gradient;
    const Vec3 third = value_noise(point, 3U).gradient;
    return Vec3{third.y - second.z, first.z - third.x, second.x - first.y};
}

/** A stored effect asset with its sub effect handle and version. */
struct EffectSlot {
    ParticleEffectAsset asset;
    ParticleEffectHandle sub{};
    std::uint64_t version{};
};

/** Everything needed to spawn or advance particles of one emitter for one step.
 */
struct StepContext {
    const ParticleEffectAsset& effect;
    const ParticleCollider* collider{};
    Transform emission{};
    Transform to_world{};
    Vec3 emitter_velocity{};
    float time{};
    float amount_ratio{1.0F};
    bool local{};
    float size_scale{1.0F};
    Vec3 wind{};
    Color tint{};
};

/** @brief Converts an emitter-local point to world space when the effect
 * simulates locally, otherwise returns it unchanged. */
[[nodiscard]] Vec3 world_point(const StepContext& context,
                               Vec3 point) noexcept {
    return context.local ? transform_point(context.to_world, point) : point;
}

/** @brief Rotates an emitter-local vector to world space when the effect
 * simulates locally, otherwise returns it unchanged. */
[[nodiscard]] Vec3 world_vector(const StepContext& context,
                                Vec3 vector) noexcept {
    return context.local ? context.to_world.basis * vector : vector;
}

/** @brief Returns the mean of the basis scale along its three axes. */
[[nodiscard]] float uniform_scale(const Basis& basis) noexcept {
    const Vec3 scale = basis_scale(basis);
    return (scale.x + scale.y + scale.z) / 3.0F;
}

/** @brief Returns @p basis with each axis normalised, removing scale. */
[[nodiscard]] Basis rotation_of(const Basis& basis) noexcept {
    return Basis{safe_normalize(basis.x, Vec3{1.0F, 0.0F, 0.0F}),
                 safe_normalize(basis.y, Vec3{0.0F, 1.0F, 0.0F}),
                 safe_normalize(basis.z, Vec3{0.0F, 0.0F, 1.0F})};
}

/** @brief Updates a particle's color, size and angle from its age, ramps,
 * curves and tint. */
void apply_display(Particle& particle, const StepContext& context) noexcept {
    const ParticleEffectAsset& effect = context.effect;
    const float offset =
        std::clamp(particle.age / particle.lifetime, 0.0F, 1.0F);
    const std::uint32_t seed = particle.seed;
    ParticleColor color{effect.color, 1.0F};
    if (!effect.color_initial_ramp.empty()) {
        const ParticleColor initial = sample_particle_gradient(
            effect.color_initial_ramp, unit_random(seed, salt_initial_ramp));
        color.color = Color{color.color.r * initial.color.r,
                            color.color.g * initial.color.g,
                            color.color.b * initial.color.b};
        color.alpha *= initial.alpha;
    }
    if (!effect.color_ramp.empty()) {
        const ParticleColor ramp =
            sample_particle_gradient(effect.color_ramp, offset);
        color.color =
            Color{color.color.r * ramp.color.r, color.color.g * ramp.color.g,
                  color.color.b * ramp.color.b};
        color.alpha *= ramp.alpha;
    }
    color.alpha *= sample_particle_curve(effect.alpha_curve, offset);
    color.alpha = std::clamp(color.alpha, 0.0F, 1.0F);
    color.color = rotate_hue(
        color.color, parameter_value(effect, ParticleParameterId::HueVariation,
                                     seed, offset));
    color.color =
        Color{color.color.r * particle.tint.r, color.color.g * particle.tint.g,
              color.color.b * particle.tint.b};
    particle.color = color;
    particle.size = effect.draw.size *
                    std::max(parameter_value(effect, ParticleParameterId::Scale,
                                             seed, offset),
                             0.0F);
    particle.angle = radians(parameter_value(effect, ParticleParameterId::Angle,
                                             seed, offset)) +
                     particle.spin;
}

/**
 * @brief Initialises @p particle from @p seed at the emission transform.
 * @return False when the amount ratio culls the particle.
 */
[[nodiscard]] bool spawn(Particle& particle, std::uint32_t seed,
                         const StepContext& context) noexcept {
    const ParticleEffectAsset& effect = context.effect;
    particle = Particle{};
    particle.seed = seed;
    particle.tint = context.tint;
    if (context.amount_ratio < 1.0F &&
        unit_random(seed, salt_ratio) >= context.amount_ratio) {
        return false;
    }
    particle.lifetime =
        std::max(effect.lifetime * (1.0F - (effect.lifetime_randomness *
                                            unit_random(seed, salt_lifetime))),
                 minimum_lifetime);
    const Vec3 local_position =
        shape_point(effect.emission, seed) + effect.emission.offset;
    const ParticleParameter& initial =
        effect.parameter(ParticleParameterId::InitialVelocity);
    const Vec3 local_velocity =
        spread_direction(effect, seed) *
        parameter_random(initial, seed, ParticleParameterId::InitialVelocity);
    if (context.local) {
        particle.position = local_position;
        particle.velocity = local_velocity;
        particle.origin = Vec3{};
        particle.axis = world_up;
    } else {
        const Basis rotation = rotation_of(context.emission.basis);
        particle.position = transform_point(context.emission, local_position);
        particle.velocity =
            (rotation * local_velocity) +
            (context.emitter_velocity * effect.inherit_velocity);
        particle.origin = context.emission.origin;
        particle.axis = rotation.y;
    }
    particle.active = true;
    apply_display(particle, context);
    return true;
}

/** Position and velocity at which a sub emitter particle is born. */
struct SubOrigin {
    Vec3 position{};
    Vec3 velocity{};
};

/** Result of integrating one particle: death, collision and the world position
 * and velocity involved. */
struct Outcome {
    bool died{};
    bool collided{};
    Vec3 where{};
    Vec3 velocity{};
};

/**
 * @brief Advances a particle by @p step applying forces, wind, damping,
 * turbulence, controlled velocity and collision.
 * @return Whether the particle died or collided and where.
 */
[[nodiscard]] Outcome integrate(Particle& particle, float step,
                                const StepContext& context) noexcept {
    const ParticleEffectAsset& effect = context.effect;
    Outcome outcome;
    particle.age += step;
    if (particle.age >= particle.lifetime) {
        outcome.died = true;
        outcome.where = world_point(context, particle.position);
        outcome.velocity = world_vector(context, particle.velocity);
        particle.active = false;
        return outcome;
    }
    const float offset = particle.age / particle.lifetime;
    const std::uint32_t seed = particle.seed;
    const auto value = [&](ParticleParameterId id) {
        return parameter_value(effect, id, seed, offset);
    };

    const Vec3 diff = particle.position - particle.origin;
    const Vec3 radial = safe_normalize(diff, Vec3{});
    const Vec3 tangent = safe_normalize(cross(particle.axis, diff), Vec3{});
    const Vec3 heading = safe_normalize(particle.velocity, Vec3{});
    const Vec3 force =
        effect.gravity +
        (heading * value(ParticleParameterId::LinearAcceleration)) +
        (radial * value(ParticleParameterId::RadialAcceleration)) +
        (tangent * value(ParticleParameterId::TangentialAcceleration));
    particle.velocity = particle.velocity + (force * step);
    if (effect.wind_influence > 0.0F) {
        const float pull =
            1.0F - std::exp(-effect.wind_influence * wind_response * step);
        particle.velocity.x += (context.wind.x - particle.velocity.x) * pull;
        particle.velocity.z += (context.wind.z - particle.velocity.z) * pull;
        particle.velocity.y +=
            context.wind.y * effect.wind_influence * wind_response * step;
    }

    const float damping = value(ParticleParameterId::Damping);
    if (damping > 0.0F) {
        const float speed = length(particle.velocity);
        if (speed > 0.0F) {
            particle.velocity =
                particle.velocity *
                (std::max(speed - (damping * step), 0.0F) / speed);
        }
    }

    const ParticleTurbulence& turbulence = effect.turbulence;
    if (turbulence.enabled) {
        const float rate =
            1.0F + (turbulence.speed_random *
                    ((unit_random(seed, salt_turbulence_speed) * 2.0F) - 1.0F));
        const Vec3 sample_point =
            (particle.position / std::max(turbulence.scale, 1e-3F)) +
            (turbulence.speed * (context.time * rate));
        const Vec3 direction = safe_normalize(curl_noise(sample_point), Vec3{});
        const float influence = std::clamp(
            value(ParticleParameterId::TurbulenceInfluence), 0.0F, 1.0F);
        const float blend =
            1.0F - std::pow(1.0F - influence, step * turbulence_reference_rate);
        const float speed = length(particle.velocity);
        particle.velocity = lerp(particle.velocity, direction * speed, blend) +
                            (direction * (turbulence.strength * step));
    }

    const Vec3 controlled =
        (radial * value(ParticleParameterId::RadialVelocity)) +
        (cross(particle.axis, diff) *
         (value(ParticleParameterId::OrbitVelocity) * two_pi));
    const Vec3 from = particle.position;
    const Vec3 to = from + ((particle.velocity + controlled) * step);
    particle.position = to;

    if (effect.collision.mode != ParticleCollisionMode::Disabled &&
        context.collider != nullptr) {
        const std::optional<ParticleContact> contact = context.collider->sweep(
            world_point(context, from), world_point(context, to));
        if (contact.has_value()) {
            outcome.where = contact->position;
            Vec3 velocity = world_vector(context, particle.velocity);
            if (effect.collision.mode == ParticleCollisionMode::HideOnContact) {
                outcome.collided = true;
                outcome.velocity = velocity;
                particle.active = false;
                outcome.died = true;
                return outcome;
            }
            const float radius = effect.collision.use_scale
                                     ? particle.size * 0.5F * context.size_scale
                                     : 0.0F;
            const Vec3 world_rest =
                contact->position +
                (contact->normal * (radius + contact_offset));
            const Vec3 normal = contact->normal;
            const float into = dot(velocity, normal);
            outcome.collided = -into > impact_speed;
            if (into < 0.0F) {
                const Vec3 slide = velocity - (normal * into);
                velocity = (slide * (1.0F - effect.collision.friction)) -
                           (normal * (into * effect.collision.bounce));
            }
            if (context.local) {
                const Basis to_local = inverse(context.to_world.basis);
                particle.position =
                    to_local * (world_rest - context.to_world.origin);
                particle.velocity = to_local * velocity;
            } else {
                particle.position = world_rest;
                particle.velocity = velocity;
            }
            outcome.velocity = velocity;
        }
    }

    particle.spin +=
        radians(value(ParticleParameterId::AngularVelocity)) * step;
    apply_display(particle, context);
    return outcome;
}

/** A gas body index keyed by its spatial hash cell. */
struct GasEntry {
    std::uint64_t key{};
    std::uint32_t index{};
};

/** A particle's world-space state while the gas solver runs. */
struct GasBody {
    Particle* particle{};
    const ParticleGas* gas{};
    const Transform* to_world{};
    Vec3 position{};
    Vec3 velocity{};
    float size{};
    float step{};
};

/** Reusable buffers for the gas solver. */
struct GasScratch {
    std::vector<GasBody> bodies;
    std::vector<GasEntry> entries;
    std::vector<Vec3> push;
    std::vector<Vec3> blend;
    std::vector<float> weight;
};

constexpr std::int64_t gas_key_offset = std::int64_t{1} << 20;
constexpr std::uint64_t gas_key_mask = (std::uint64_t{1} << 21U) - 1U;
constexpr float mover_reach = 1.5F;
constexpr float mover_wake_rate = 6.0F;

/** @brief Packs three integer cell coordinates into one 63-bit spatial hash
 * key. */
[[nodiscard]] std::uint64_t gas_key(std::int64_t x, std::int64_t y,
                                    std::int64_t z) noexcept {
    const auto pack = [](std::int64_t value) {
        return static_cast<std::uint64_t>(value + gas_key_offset) &
               gas_key_mask;
    };
    return pack(x) | (pack(y) << 21U) | (pack(z) << 42U);
}

/** @brief Returns the integer grid cell containing @p position for cell size @p
 * reach. */
[[nodiscard]] std::array<std::int64_t, 3> gas_cell(Vec3 position,
                                                   float reach) noexcept {
    return {static_cast<std::int64_t>(std::floor(position.x / reach)),
            static_cast<std::int64_t>(std::floor(position.y / reach)),
            static_cast<std::int64_t>(std::floor(position.z / reach))};
}

/** @brief Returns the unit direction pushing @p self away from @p other, a
 * seeded random one when they coincide. */
[[nodiscard]] Vec3 separation(const GasBody& self, const GasBody& other,
                              Vec3 offset) noexcept {
    const float size = length(offset);
    if (size > 1e-6F) {
        return offset / size;
    }
    const std::uint32_t mixed =
        mix_bits(self.particle->seed ^ mix_bits(other.particle->seed));
    return safe_normalize(Vec3{unit_random(mixed, 1U) - 0.5F,
                               unit_random(mixed, 2U) - 0.5F,
                               unit_random(mixed, 3U) - 0.5F},
                          world_up);
}

/** @brief Accumulates pairwise push, velocity blend and weight for overlapping
 * gas bodies using a sorted spatial hash. */
void accumulate_pressure(GasScratch& scratch) {
    float reach = 0.0F;
    for (const GasBody& body : scratch.bodies) {
        reach = std::max(reach, body.size * body.gas->spacing);
    }
    if (reach <= 0.0F) {
        return;
    }
    scratch.entries.clear();
    for (std::uint32_t index = 0; index < scratch.bodies.size(); ++index) {
        const auto cell = gas_cell(scratch.bodies[index].position, reach);
        scratch.entries.push_back(
            GasEntry{gas_key(cell[0], cell[1], cell[2]), index});
    }
    std::ranges::sort(scratch.entries, {}, &GasEntry::key);
    for (const GasEntry& entry : scratch.entries) {
        const GasBody& self = scratch.bodies[entry.index];
        const auto cell = gas_cell(self.position, reach);
        for (std::int64_t dz = -1; dz <= 1; ++dz) {
            for (std::int64_t dy = -1; dy <= 1; ++dy) {
                for (std::int64_t dx = -1; dx <= 1; ++dx) {
                    const std::uint64_t key =
                        gas_key(cell[0] + dx, cell[1] + dy, cell[2] + dz);
                    auto next = std::ranges::lower_bound(scratch.entries, key,
                                                         {}, &GasEntry::key);
                    for (; next != scratch.entries.end() && next->key == key;
                         ++next) {
                        if (next->index == entry.index) {
                            continue;
                        }
                        const GasBody& other = scratch.bodies[next->index];
                        const Vec3 offset = self.position - other.position;
                        const float range =
                            0.5F * (self.size + other.size) * self.gas->spacing;
                        const float distance = length(offset);
                        if (range <= 0.0F || distance >= range) {
                            continue;
                        }
                        const float overlap = 1.0F - (distance / range);
                        scratch.push[entry.index] =
                            scratch.push[entry.index] +
                            (separation(self, other, offset) * overlap);
                        scratch.blend[entry.index] =
                            scratch.blend[entry.index] +
                            ((other.velocity - self.velocity) * overlap);
                        scratch.weight[entry.index] += overlap;
                    }
                }
            }
        }
    }
}

/** @brief Pushes a gas body with a moving box, adding surface velocity and
 * moving it out when it penetrates. */
void stir(GasBody& body, const ParticleMover& mover) {
    const Basis rotation =
        Basis{safe_normalize(mover.transform.basis.x, Vec3{1.0F, 0.0F, 0.0F}),
              safe_normalize(mover.transform.basis.y, Vec3{0.0F, 1.0F, 0.0F}),
              safe_normalize(mover.transform.basis.z, Vec3{0.0F, 0.0F, 1.0F})};
    const Vec3 local =
        transposed(rotation) * (body.position - mover.transform.origin);
    const Vec3 extent = mover.half_extents;
    const Vec3 closest{std::clamp(local.x, -extent.x, extent.x),
                       std::clamp(local.y, -extent.y, extent.y),
                       std::clamp(local.z, -extent.z, extent.z)};
    const float radius = body.size * 0.5F;
    const float reach =
        std::max({extent.x, extent.y, extent.z}) * mover_reach + radius;
    const Vec3 outside = local - closest;
    const float distance = length(outside);
    if (distance > reach) {
        return;
    }
    const Vec3 arm = rotation * closest;
    const Vec3 surface_velocity =
        mover.velocity + cross(mover.angular_velocity, arm);
    const float strength = body.gas->stir;
    const float weight = 1.0F - (distance / reach);
    const float wake =
        std::clamp(strength * weight * body.step * mover_wake_rate, 0.0F, 1.0F);
    body.velocity = lerp(body.velocity, surface_velocity, wake);
    if (distance >= radius) {
        return;
    }
    Vec3 normal{};
    if (distance > 1e-6F) {
        normal = outside / distance;
    } else {
        const Vec3 depth = extent - abs(local);
        if (depth.x <= depth.y && depth.x <= depth.z) {
            normal = Vec3{local.x < 0.0F ? -1.0F : 1.0F, 0.0F, 0.0F};
        } else if (depth.y <= depth.z) {
            normal = Vec3{0.0F, local.y < 0.0F ? -1.0F : 1.0F, 0.0F};
        } else {
            normal = Vec3{0.0F, 0.0F, local.z < 0.0F ? -1.0F : 1.0F};
        }
    }
    const Vec3 face =
        distance > 1e-6F
            ? closest
            : Vec3{normal.x != 0.0F ? normal.x * extent.x : local.x,
                   normal.y != 0.0F ? normal.y * extent.y : local.y,
                   normal.z != 0.0F ? normal.z * extent.z : local.z};
    const Vec3 world_normal = rotation * normal;
    body.position =
        mover.transform.origin + (rotation * face) + (world_normal * radius);
    const float into = dot(body.velocity - surface_velocity, world_normal);
    if (into < 0.0F) {
        body.velocity = body.velocity - (world_normal * (into * strength));
    }
}

/** @brief Applies pressure, viscosity and mover stirring to all gas bodies and
 * writes the results back to their particles. */
void resolve_gas(GasScratch& scratch, std::span<const ParticleMover> movers) {
    const std::size_t count = scratch.bodies.size();
    scratch.push.assign(count, Vec3{});
    scratch.blend.assign(count, Vec3{});
    scratch.weight.assign(count, 0.0F);
    accumulate_pressure(scratch);
    for (std::size_t index = 0; index < count; ++index) {
        GasBody& body = scratch.bodies[index];
        const ParticleGas& gas = *body.gas;
        body.velocity =
            body.velocity + (scratch.push[index] * (gas.pressure * body.step));
        if (scratch.weight[index] > 0.0F) {
            const float blend =
                std::clamp(gas.viscosity * body.step * 10.0F, 0.0F, 1.0F);
            body.velocity = body.velocity + (scratch.blend[index] *
                                             (blend / scratch.weight[index]));
        }
        for (const ParticleMover& mover : movers) {
            stir(body, mover);
        }
        Particle& particle = *body.particle;
        if (body.to_world != nullptr) {
            const Basis to_local = inverse(body.to_world->basis);
            particle.velocity = to_local * body.velocity;
            particle.position =
                to_local * (body.position - body.to_world->origin);
        } else {
            particle.velocity = body.velocity;
            particle.position = body.position;
        }
    }
}

} // namespace

/** Private state of ParticleWorld: effects, emitters, wind, per-step plans and
 * gas scratch. */
struct ParticleWorld::Impl {
    /**
     * @brief Finds the next inactive particle at the emit cursor and advances
     * the cursor.
     * @return Null when the pool is full.
     */
    [[nodiscard]] static Particle*
    free_particle(ParticleEmitter& emitter) noexcept;

    Vec3 wind{};
    SlotMap<EffectSlot, ParticleEffectTag> effects;
    SlotMap<ParticleEmitter, ParticleEmitterTag> emitters;
    std::vector<std::pair<Guid, ParticleEffectHandle>> asset_effects;
    GasScratch gas_scratch;
    ParticleStats stats{};
    std::uint64_t next_version{};

    /** One emitter's work for the current update: its effect slots, scaled time
     * and the origin path. */
    struct Plan {
        ParticleEmitter* emitter{};
        EffectSlot* slot{};
        const EffectSlot* sub{};
        float scaled{};
        Vec3 start{};
        Vec3 end{};
    };

    std::vector<Plan> plans;

    /**
     * @brief Syncs an emitter with its effect, restarts it when needed and
     * fills @p plan.
     * @return False when the emitter has nothing to simulate this update.
     */
    [[nodiscard]] bool prepare(ParticleEmitterHandle handle,
                               ParticleEmitter& emitter, float delta_seconds,
                               Plan& plan);
    /** @brief Records the emitter's transform, counts live particles and tracks
     * idle time. */
    static void finish(ParticleEmitter& emitter, float delta_seconds) noexcept;
    /** @brief Collects the active particles of all gas effects in the plans
     * into the gas scratch, with the time per substep. */
    void gather_gas(std::uint32_t steps);
    /** @brief Advances a group of emitters in shared substeps, resolving gas
     * between substeps. */
    void advance_group(std::span<const ParticleEmitterHandle> handles,
                       float delta_seconds, const ParticleCollider* collider,
                       std::span<const ParticleMover> movers);
    /** @brief Clears an emitter's particles and timing, picks a new seed and
     * runs the effect's preprocess steps. */
    void restart(ParticleEmitterHandle handle, ParticleEmitter& emitter,
                 const EffectSlot& slot, const EffectSlot* sub);
    /** @brief Advances one emitter by @p step_seconds: integrates particles,
     * emits new ones, then bursts and requested spawns. */
    void step(ParticleEmitter& emitter, const EffectSlot& slot,
              const EffectSlot* sub, float step_seconds, Vec3 origin,
              const ParticleCollider* collider);
    /** @brief Spawns the parent effect's sub emitter particles at @p origin
     * from the free sub particle slots. */
    void emit_sub(ParticleEmitter& emitter, const ParticleEffectAsset& parent,
                  const EffectSlot* sub, const SubOrigin& origin,
                  const ParticleCollider* collider);
    /** @brief Counts a collision and spawns sub emitter particles according to
     * the sub emitter mode. */
    void react(ParticleEmitter& emitter, const ParticleEffectAsset& parent,
               const EffectSlot* sub, Particle& particle,
               const Outcome& outcome, float step_seconds,
               const StepContext& context, const ParticleCollider* collider);
};

Particle*
ParticleWorld::Impl::free_particle(ParticleEmitter& emitter) noexcept {
    const auto pool = static_cast<std::uint32_t>(emitter.particles_.size());
    for (std::uint32_t probe = 0; probe < pool; ++probe) {
        const std::uint32_t index = (emitter.emit_cursor_ + probe) % pool;
        if (!emitter.particles_[index].active) {
            emitter.emit_cursor_ = (index + 1) % pool;
            return &emitter.particles_[index];
        }
    }
    return nullptr;
}

void ParticleWorld::Impl::restart(ParticleEmitterHandle handle,
                                  ParticleEmitter& emitter,
                                  const EffectSlot& slot,
                                  const EffectSlot* sub) {
    emitter.restart_pending_ = false;
    for (Particle& particle : emitter.particles_) {
        particle = Particle{};
    }
    for (Particle& particle : emitter.sub_particles_) {
        particle = Particle{};
    }
    emitter.phase_ = 0.0F;
    emitter.cycle_ = 0;
    emitter.elapsed_ = 0.0F;
    emitter.idle_ = 0.0F;
    emitter.bursts_ = 0;
    emitter.sub_cursor_ = 0;
    ++emitter.restarts_;
    emitter.current_seed_ =
        emitter.seed_ != 0 ? emitter.seed_
                           : mix_bits((handle.index * golden) ^
                                      mix_bits(emitter.restarts_ +
                                               (handle.generation << 20U)));
    const float preprocess = slot.asset.preprocess;
    if (preprocess <= 0.0F) {
        return;
    }
    const auto steps = static_cast<std::uint32_t>(
        std::ceil(preprocess / particle_preprocess_step_seconds));
    const float step_seconds = preprocess / static_cast<float>(steps);
    for (std::uint32_t index = 0; index < steps; ++index) {
        step(emitter, slot, sub, step_seconds, emitter.transform_.origin,
             nullptr);
    }
}

void ParticleWorld::Impl::emit_sub(ParticleEmitter& emitter,
                                   const ParticleEffectAsset& parent,
                                   const EffectSlot* sub,
                                   const SubOrigin& origin,
                                   const ParticleCollider* collider) {
    if (sub == nullptr || emitter.sub_particles_.empty()) {
        return;
    }
    const StepContext context{
        sub->asset,  collider, Transform{Basis{}, origin.position},
        Transform{}, Vec3{},   emitter.elapsed_,
        1.0F,        false};
    const auto pool = static_cast<std::uint32_t>(emitter.sub_particles_.size());
    for (std::uint32_t count = 0; count < parent.sub_emitter.amount; ++count) {
        std::uint32_t found = pool;
        for (std::uint32_t probe = 0; probe < pool; ++probe) {
            const std::uint32_t index = (emitter.sub_cursor_ + probe) % pool;
            if (!emitter.sub_particles_[index].active) {
                found = index;
                break;
            }
        }
        if (found == pool) {
            return;
        }
        emitter.sub_cursor_ = (found + 1) % pool;
        const std::uint32_t seed =
            mix_bits(emitter.current_seed_ ^
                     mix_bits(0xB5297A4DU + (emitter.bursts_++)));
        Particle& particle = emitter.sub_particles_[found];
        if (spawn(particle, seed, context) &&
            parent.sub_emitter.keep_velocity) {
            particle.velocity = particle.velocity + origin.velocity;
        }
    }
}

void ParticleWorld::Impl::react(ParticleEmitter& emitter,
                                const ParticleEffectAsset& parent,
                                const EffectSlot* sub, Particle& particle,
                                const Outcome& outcome, float step_seconds,
                                const StepContext& context,
                                const ParticleCollider* collider) {
    if (outcome.collided) {
        ++stats.collisions;
    }
    if (sub == nullptr) {
        return;
    }
    switch (parent.sub_emitter.mode) {
    case ParticleSubEmitterMode::AtEnd:
        if (outcome.died && !outcome.collided) {
            emit_sub(emitter, parent, sub,
                     SubOrigin{outcome.where, outcome.velocity}, collider);
        }
        break;
    case ParticleSubEmitterMode::AtCollision:
        if (outcome.collided) {
            emit_sub(emitter, parent, sub,
                     SubOrigin{outcome.where, outcome.velocity}, collider);
        }
        break;
    case ParticleSubEmitterMode::Constant: {
        if (!particle.active) {
            break;
        }
        const float interval =
            1.0F / std::max(parent.sub_emitter.frequency, 1e-3F);
        particle.sub_timer += step_seconds;
        while (particle.sub_timer >= interval) {
            particle.sub_timer -= interval;
            emit_sub(emitter, parent, sub,
                     SubOrigin{world_point(context, particle.position),
                               world_vector(context, particle.velocity)},
                     collider);
        }
        break;
    }
    case ParticleSubEmitterMode::Disabled:
        break;
    }
}

void ParticleWorld::Impl::step(ParticleEmitter& emitter, const EffectSlot& slot,
                               const EffectSlot* sub, float step_seconds,
                               Vec3 origin, const ParticleCollider* collider) {
    const ParticleEffectAsset& effect = slot.asset;
    const bool local = effect.local_coords;
    const StepContext context{
        effect,
        collider,
        Transform{emitter.transform_.basis, origin},
        emitter.transform_,
        emitter.velocity_,
        emitter.elapsed_,
        std::clamp(emitter.amount_ratio_, 0.0F, 1.0F),
        local,
        local ? uniform_scale(emitter.transform_.basis) : 1.0F,
        local ? inverse_orthonormal(emitter.transform_).basis * wind : wind,
        emitter.tint_};
    for (Particle& particle : emitter.particles_) {
        if (!particle.active) {
            continue;
        }
        const Outcome outcome = integrate(particle, step_seconds, context);
        react(emitter, effect, sub, particle, outcome, step_seconds, context,
              collider);
    }
    if (sub != nullptr) {
        const StepContext sub_context{
            sub->asset,       collider, Transform{}, Transform{}, Vec3{},
            emitter.elapsed_, 1.0F,     false,       1.0F,        wind,
            emitter.tint_};
        for (Particle& particle : emitter.sub_particles_) {
            if (particle.active) {
                const Outcome outcome =
                    integrate(particle, step_seconds, sub_context);
                if (outcome.collided) {
                    ++stats.collisions;
                }
            }
        }
    }

    const auto amount = static_cast<std::uint32_t>(emitter.particles_.size());
    const float lifetime = std::max(effect.lifetime, minimum_lifetime);
    if (emitter.emitting_ && amount > 0) {
        const float previous = emitter.phase_;
        float phase = previous + (step_seconds / lifetime);
        const bool wrapped = phase >= 1.0F;
        if (wrapped) {
            phase = std::fmod(phase, 1.0F);
        }
        struct Interval {
            float from;
            float to;
            float remaining;
            std::uint64_t cycle;
        };
        std::array<Interval, 2> intervals{};
        std::size_t interval_count = 0;
        if (!wrapped) {
            intervals[interval_count++] =
                Interval{previous, phase, phase, emitter.cycle_};
        } else {
            intervals[interval_count++] =
                Interval{previous, 1.0F, 1.0F + phase, emitter.cycle_};
            if (!effect.one_shot) {
                intervals[interval_count++] =
                    Interval{0.0F, phase, phase, emitter.cycle_ + 1};
            }
        }
        for (std::size_t which = 0; which < interval_count; ++which) {
            const Interval& interval = intervals[which];
            for (std::uint32_t index = 0; index < amount; ++index) {
                const std::uint32_t number = static_cast<std::uint32_t>(
                    (interval.cycle * amount) + index);
                const std::uint32_t seed =
                    mix_bits(emitter.current_seed_ ^ mix_bits(number));
                float restart_phase =
                    static_cast<float>(index) / static_cast<float>(amount);
                if (effect.randomness > 0.0F) {
                    restart_phase += effect.randomness *
                                     unit_random(seed, salt_phase) /
                                     static_cast<float>(amount);
                }
                restart_phase *= 1.0F - effect.explosiveness;
                if (restart_phase < interval.from ||
                    restart_phase >= interval.to) {
                    continue;
                }
                Particle& particle = emitter.particles_[index];
                if (!spawn(particle, seed, context)) {
                    continue;
                }
                const float local_delta =
                    std::clamp((interval.remaining - restart_phase) * lifetime,
                               0.0F, step_seconds);
                const Outcome outcome =
                    integrate(particle, local_delta, context);
                react(emitter, effect, sub, particle, outcome, local_delta,
                      context, collider);
            }
        }
        emitter.phase_ = phase;
        if (wrapped) {
            ++emitter.cycle_;
            if (effect.one_shot) {
                emitter.emitting_ = false;
                emitter.phase_ = 0.0F;
            }
        }
    }

    StepContext burst_context = context;
    burst_context.amount_ratio = 1.0F;
    while (emitter.burst_pending_ > 0 && amount > 0) {
        --emitter.burst_pending_;
        Particle* free_slot = free_particle(emitter);
        if (free_slot == nullptr) {
            emitter.burst_pending_ = 0;
            break;
        }
        const std::uint32_t seed = mix_bits(
            emitter.current_seed_ ^ mix_bits(0x68E31DA4U + emitter.bursts_++));
        static_cast<void>(spawn(*free_slot, seed, burst_context));
    }
    for (const ParticleSpawn& request : emitter.pending_spawns_) {
        Particle* free_slot = free_particle(emitter);
        if (free_slot == nullptr) {
            break;
        }
        const std::uint32_t seed = mix_bits(
            emitter.current_seed_ ^ mix_bits(0x3C6EF372U + emitter.bursts_++));
        if (!spawn(*free_slot, seed, burst_context)) {
            continue;
        }
        const Vec3 base = local ? Vec3{} : burst_context.emission.origin;
        free_slot->position = request.position + (free_slot->position - base);
        free_slot->origin = request.position;
        free_slot->velocity = free_slot->velocity + request.velocity;
        free_slot->tint = request.tint;
        apply_display(*free_slot, burst_context);
    }
    emitter.pending_spawns_.clear();
    emitter.elapsed_ += step_seconds;
}

bool ParticleWorld::Impl::prepare(ParticleEmitterHandle handle,
                                  ParticleEmitter& emitter, float delta_seconds,
                                  Plan& plan) {
    EffectSlot* slot = effects.find(emitter.effect_);
    if (slot == nullptr) {
        emitter.particles_.clear();
        emitter.sub_particles_.clear();
        emitter.alive_ = 0;
        emitter.previous_transform_ = emitter.transform_;
        return false;
    }
    const ParticleEffectAsset& effect = slot->asset;
    if (effect.field.enabled) {
        emitter.particles_.clear();
        emitter.sub_particles_.clear();
        emitter.alive_ = 0;
        emitter.effect_version_ = slot->version;
        emitter.sub_version_ = 0;
        emitter.previous_transform_ = emitter.transform_;
        emitter.restart_pending_ = true;
        if (emitter.enabled_ && !emitter.suspended_) {
            const float seconds =
                delta_seconds * std::max(emitter.speed_scale_, 0.0F);
            advance_particle_field(effect.field, wind * effect.wind_influence,
                                   seconds, emitter.field_state_);
            emitter.elapsed_ += seconds;
        }
        return false;
    }
    const EffectSlot* sub =
        effect.sub_emitter.mode != ParticleSubEmitterMode::Disabled
            ? effects.find(slot->sub)
            : nullptr;
    const std::uint64_t sub_version = sub != nullptr ? sub->version : 0;
    emitter.local_ = effect.local_coords;
    if (emitter.effect_version_ != slot->version ||
        emitter.sub_version_ != sub_version) {
        const std::uint32_t amount =
            std::min(effect.amount, particle_effect_max_amount);
        if (emitter.particles_.size() != amount) {
            emitter.particles_.assign(amount, Particle{});
            emitter.restart_pending_ = true;
        }
        const std::size_t sub_amount =
            sub != nullptr
                ? std::min(sub->asset.amount, particle_effect_max_amount)
                : 0;
        if (emitter.sub_particles_.size() != sub_amount) {
            emitter.sub_particles_.assign(sub_amount, Particle{});
        }
        emitter.effect_version_ = slot->version;
        emitter.sub_version_ = sub_version;
    }
    if (emitter.restart_pending_) {
        restart(handle, emitter, *slot, sub);
    }
    if (!emitter.enabled_ || emitter.suspended_) {
        emitter.previous_transform_ = emitter.transform_;
        return false;
    }
    if (delta_seconds > 0.0F && emitter.moved_) {
        emitter.velocity_ =
            (emitter.transform_.origin - emitter.previous_transform_.origin) /
            delta_seconds;
    } else if (!emitter.moved_) {
        emitter.velocity_ = Vec3{};
    }
    emitter.moved_ = false;
    plan = Plan{&emitter,
                slot,
                sub,
                delta_seconds * std::max(emitter.speed_scale_, 0.0F),
                emitter.previous_transform_.origin,
                emitter.transform_.origin};
    return true;
}

void ParticleWorld::Impl::finish(ParticleEmitter& emitter,
                                 float delta_seconds) noexcept {
    emitter.previous_transform_ = emitter.transform_;
    std::uint32_t alive = 0;
    for (const Particle& particle : emitter.particles_) {
        alive += particle.active ? 1U : 0U;
    }
    for (const Particle& particle : emitter.sub_particles_) {
        alive += particle.active ? 1U : 0U;
    }
    emitter.alive_ = alive;
    emitter.idle_ = (!emitter.emitting_ && alive == 0)
                        ? emitter.idle_ + delta_seconds
                        : 0.0F;
}

void ParticleWorld::Impl::gather_gas(std::uint32_t steps) {
    gas_scratch.bodies.clear();
    for (const Plan& plan : plans) {
        const ParticleEffectAsset& effect = plan.slot->asset;
        if (!effect.gas.enabled || plan.scaled <= 0.0F) {
            continue;
        }
        ParticleEmitter& emitter = *plan.emitter;
        const bool local = effect.local_coords;
        const float scale =
            local ? uniform_scale(emitter.transform_.basis) : 1.0F;
        for (Particle& particle : emitter.particles_) {
            if (!particle.active) {
                continue;
            }
            gas_scratch.bodies.push_back(GasBody{
                &particle, &effect.gas, local ? &emitter.transform_ : nullptr,
                local ? transform_point(emitter.transform_, particle.position)
                      : particle.position,
                local ? emitter.transform_.basis * particle.velocity
                      : particle.velocity,
                particle.size * scale,
                plan.scaled / static_cast<float>(steps)});
        }
    }
}

void ParticleWorld::Impl::advance_group(
    std::span<const ParticleEmitterHandle> handles, float delta_seconds,
    const ParticleCollider* collider, std::span<const ParticleMover> movers) {
    plans.clear();
    float longest = 0.0F;
    for (const ParticleEmitterHandle handle : handles) {
        ParticleEmitter& emitter = emitters.at(handle);
        Plan plan{};
        if (!prepare(handle, emitter, delta_seconds, plan)) {
            continue;
        }
        longest = std::max(longest, plan.scaled);
        plans.push_back(plan);
    }
    const auto steps = static_cast<std::uint32_t>(
        std::max(std::ceil(longest / particle_max_step_seconds), 1.0F));
    if (longest > 0.0F) {
        for (std::uint32_t index = 0; index < steps; ++index) {
            gather_gas(steps);
            if (!gas_scratch.bodies.empty()) {
                resolve_gas(gas_scratch, movers);
            }
            const float fraction =
                static_cast<float>(index + 1) / static_cast<float>(steps);
            for (const Plan& plan : plans) {
                if (plan.scaled > 0.0F) {
                    step(*plan.emitter, *plan.slot, plan.sub,
                         plan.scaled / static_cast<float>(steps),
                         lerp(plan.start, plan.end, fraction), collider);
                }
            }
        }
    }
    for (const Plan& plan : plans) {
        finish(*plan.emitter, delta_seconds);
    }
}

void ParticleEmitter::set_effect(ParticleEffectHandle effect) noexcept {
    if (effect_ == effect) {
        return;
    }
    effect_ = effect;
    effect_version_ = 0;
    particles_.clear();
    sub_particles_.clear();
    restart_pending_ = true;
}

ParticleEffectHandle ParticleEmitter::effect() const noexcept {
    return effect_;
}

void ParticleEmitter::set_enabled(bool enabled) noexcept {
    enabled_ = enabled;
}

bool ParticleEmitter::enabled() const noexcept {
    return enabled_;
}

void ParticleEmitter::set_suspended(bool suspended) noexcept {
    suspended_ = suspended;
}

bool ParticleEmitter::suspended() const noexcept {
    return suspended_;
}

void ParticleEmitter::set_emitting(bool emitting) noexcept {
    if (emitting && !emitting_ && alive_ == 0) {
        restart_pending_ = true;
    }
    emitting_ = emitting;
}

bool ParticleEmitter::emitting() const noexcept {
    return emitting_;
}

void ParticleEmitter::set_speed_scale(float scale) noexcept {
    speed_scale_ = scale;
}

float ParticleEmitter::speed_scale() const noexcept {
    return speed_scale_;
}

void ParticleEmitter::set_amount_ratio(float ratio) noexcept {
    amount_ratio_ = std::clamp(ratio, 0.0F, 1.0F);
}

float ParticleEmitter::amount_ratio() const noexcept {
    return amount_ratio_;
}

void ParticleEmitter::set_tint(Color tint) noexcept {
    tint_ = tint;
}

Color ParticleEmitter::tint() const noexcept {
    return tint_;
}

const ParticleFieldState& ParticleEmitter::field_state() const noexcept {
    return field_state_;
}

void ParticleEmitter::set_seed(std::uint32_t seed) noexcept {
    seed_ = seed;
}

std::uint32_t ParticleEmitter::seed() const noexcept {
    return seed_;
}

void ParticleEmitter::restart() noexcept {
    restart_pending_ = true;
    emitting_ = true;
}

void ParticleEmitter::burst(std::uint32_t count) noexcept {
    burst_pending_ += count;
}

void ParticleEmitter::emit(const ParticleSpawn& spawn) {
    if (pending_spawns_.size() < particle_effect_max_amount) {
        pending_spawns_.push_back(spawn);
    }
}

void ParticleEmitter::clear() noexcept {
    for (Particle& particle : particles_) {
        particle.active = false;
    }
    for (Particle& particle : sub_particles_) {
        particle.active = false;
    }
    alive_ = 0;
}

void ParticleEmitter::set_transform(const Transform& transform) noexcept {
    transform_ = transform;
    moved_ = true;
}

void ParticleEmitter::teleport(const Transform& transform) noexcept {
    transform_ = transform;
    previous_transform_ = transform;
    velocity_ = Vec3{};
    moved_ = false;
}

const Transform& ParticleEmitter::transform() const noexcept {
    return transform_;
}

Vec3 ParticleEmitter::velocity() const noexcept {
    return velocity_;
}

std::span<const Particle> ParticleEmitter::particles() const noexcept {
    return particles_;
}

std::span<const Particle> ParticleEmitter::sub_particles() const noexcept {
    return sub_particles_;
}

std::uint32_t ParticleEmitter::alive() const noexcept {
    return alive_;
}

bool ParticleEmitter::active() const noexcept {
    return emitting_ || alive_ > 0;
}

float ParticleEmitter::elapsed() const noexcept {
    return elapsed_;
}

std::optional<Aabb> ParticleEmitter::bounds() const noexcept {
    std::optional<Aabb> result;
    const auto include = [&result](Vec3 point, float radius) {
        const Aabb box{point - Vec3{radius, radius, radius},
                       point + Vec3{radius, radius, radius}};
        result = result.has_value() ? merge(*result, box) : box;
    };
    for (const Particle& particle : particles_) {
        if (particle.active) {
            include(local_ ? transform_point(transform_, particle.position)
                           : particle.position,
                    particle.size * 0.5F);
        }
    }
    for (const Particle& particle : sub_particles_) {
        if (particle.active) {
            include(particle.position, particle.size * 0.5F);
        }
    }
    return result;
}

ParticleWorld::ParticleWorld() : impl_{std::make_unique<Impl>()} {}

ParticleWorld::~ParticleWorld() = default;

ParticleWorld::ParticleWorld(ParticleWorld&&) noexcept = default;

ParticleWorld& ParticleWorld::operator=(ParticleWorld&&) noexcept = default;

ParticleEffectHandle
ParticleWorld::add_effect(ParticleEffectAsset effect,
                          ParticleEffectHandle sub_effect) {
    return impl_->effects.emplace(
        EffectSlot{std::move(effect), sub_effect, ++impl_->next_version});
}

bool ParticleWorld::has_effect(ParticleEffectHandle handle) const noexcept {
    return impl_->effects.contains(handle);
}

const ParticleEffectAsset&
ParticleWorld::effect(ParticleEffectHandle handle) const {
    return impl_->effects.at(handle).asset;
}

void ParticleWorld::replace_effect(ParticleEffectHandle handle,
                                   ParticleEffectAsset effect,
                                   ParticleEffectHandle sub_effect) {
    EffectSlot& slot = impl_->effects.at(handle);
    slot.asset = std::move(effect);
    slot.sub = sub_effect;
    slot.version = ++impl_->next_version;
}

void ParticleWorld::destroy_effect(ParticleEffectHandle handle) {
    impl_->effects.erase(handle);
    std::erase_if(impl_->asset_effects, [handle](const auto& entry) {
        return entry.second == handle;
    });
}

std::span<const ParticleEffectHandle> ParticleWorld::effects() const noexcept {
    return impl_->effects.handles();
}

ParticleEffectHandle
ParticleWorld::find_asset_effect(Guid asset) const noexcept {
    for (const auto& [known, handle] : impl_->asset_effects) {
        if (known == asset && impl_->effects.contains(handle)) {
            return handle;
        }
    }
    return {};
}

void ParticleWorld::bind_asset_effect(Guid asset, ParticleEffectHandle handle) {
    std::erase_if(impl_->asset_effects,
                  [asset](const auto& entry) { return entry.first == asset; });
    impl_->asset_effects.emplace_back(asset, handle);
}

ParticleEffectHandle
ParticleWorld::sub_effect(ParticleEffectHandle handle) const noexcept {
    const EffectSlot* slot = impl_->effects.find(handle);
    return slot != nullptr ? slot->sub : ParticleEffectHandle{};
}

ParticleEmitterHandle ParticleWorld::create_emitter() {
    return impl_->emitters.emplace();
}

bool ParticleWorld::has_emitter(ParticleEmitterHandle handle) const noexcept {
    return impl_->emitters.contains(handle);
}

ParticleEmitter& ParticleWorld::emitter(ParticleEmitterHandle handle) {
    return impl_->emitters.at(handle);
}

const ParticleEmitter&
ParticleWorld::emitter(ParticleEmitterHandle handle) const {
    return impl_->emitters.at(handle);
}

void ParticleWorld::destroy_emitter(ParticleEmitterHandle handle) {
    impl_->emitters.erase(handle);
}

std::span<const ParticleEmitterHandle>
ParticleWorld::emitters() const noexcept {
    return impl_->emitters.handles();
}

void ParticleWorld::set_wind(Vec3 velocity) noexcept {
    impl_->wind = velocity;
}

Vec3 ParticleWorld::wind() const noexcept {
    return impl_->wind;
}

void ParticleWorld::advance(float delta_seconds,
                            const ParticleCollider* collider,
                            std::span<const ParticleMover> movers) {
    VOXEL_PROFILE_ZONE("simulate");
    impl_->stats = ParticleStats{};
    std::vector<ParticleEmitterHandle> ordered{
        impl_->emitters.handles().begin(), impl_->emitters.handles().end()};
    std::ranges::sort(ordered, {}, &ParticleEmitterHandle::index);
    impl_->advance_group(ordered, delta_seconds, collider, movers);
    for (const ParticleEmitterHandle handle : ordered) {
        const ParticleEmitter& emitter = impl_->emitters.at(handle);
        ++impl_->stats.emitters;
        impl_->stats.alive += emitter.alive_;
        if (emitter.enabled_ && !emitter.suspended_ && emitter.active()) {
            ++impl_->stats.simulating;
        }
    }
}

void ParticleWorld::advance(ParticleEmitterHandle handle, float delta_seconds,
                            const ParticleCollider* collider,
                            std::span<const ParticleMover> movers) {
    static_cast<void>(impl_->emitters.at(handle));
    impl_->advance_group(std::span<const ParticleEmitterHandle>{&handle, 1},
                         delta_seconds, collider, movers);
}

const ParticleStats& ParticleWorld::stats() const noexcept {
    return impl_->stats;
}

} // namespace voxel
