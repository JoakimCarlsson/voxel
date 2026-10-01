#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/property.hpp>

namespace voxel {

/**
 * Version of the `.particles` file format.
 */
inline constexpr std::uint32_t particle_effect_format_version = 1;
/**
 * File extension of particle effect assets.
 */
inline constexpr std::string_view particle_effect_extension = ".particles";
/**
 * Upper bound on an effect's particle amount.
 */
inline constexpr std::uint32_t particle_effect_max_amount = 65536;
/**
 * Upper bound on particles a sub emitter spawns per trigger.
 */
inline constexpr std::uint32_t sub_emitter_max_amount = 1024;
/**
 * Upper bound on particles in a field.
 */
inline constexpr std::uint32_t particle_field_max_count = 262144;
/**
 * Upper bound on a field extent in meters.
 */
inline constexpr float particle_field_max_extent = 256.0F;
/**
 * Upper bound on field density in particles per cubic meter.
 */
inline constexpr float particle_field_max_density = 1024.0F;
/**
 * Number of samples a field colour ramp is baked to.
 */
inline constexpr std::size_t particle_field_ramp_samples = 16;
/**
 * Number of impact samples a field tracks.
 */
inline constexpr std::size_t particle_impact_samples = 8;
/**
 * Upper bound on points in a curve.
 */
inline constexpr std::size_t particle_curve_max_points = 32;
/**
 * Upper bound on stops in a gradient.
 */
inline constexpr std::size_t particle_gradient_max_stops = 16;

/**
 * Volume particles are spawned in.
 */
enum class ParticleEmissionShape : std::uint8_t {
    Point,
    Sphere,
    SphereSurface,
    Box,
    Ring
};

/**
 * How particles react to scene collision.
 */
enum class ParticleCollisionMode : std::uint8_t {
    Disabled,
    Rigid,
    HideOnContact
};

/**
 * When a particle triggers its sub emitter.
 */
enum class ParticleSubEmitterMode : std::uint8_t {
    Disabled,
    Constant,
    AtEnd,
    AtCollision
};

/**
 * Shape drawn for each particle.
 */
enum class ParticleSprite : std::uint8_t {
    Soft,
    Disc,
    Smoke,
    Cube,
    Streak,
    Ring
};

/**
 * How a particle quad is oriented.
 */
enum class ParticleBillboard : std::uint8_t { Camera, Velocity, Horizontal };

/**
 * How a particle is lit.
 */
enum class ParticleShading : std::uint8_t { Unlit, Lit, Volumetric, Analytic };

/**
 * Render layer a particle is drawn in.
 */
enum class ParticleLayer : std::uint8_t { Scene, Sharp };

/**
 * Whether field particles stop under cover.
 */
enum class ParticleFieldCover : std::uint8_t { Ignore, Stop };

/**
 * Blend mode of a particle.
 */
enum class ParticleBlend : std::uint8_t { Alpha, Additive };

/**
 * Interpolation between curve points.
 */
enum class ParticleCurveInterpolation : std::uint8_t { Linear, Smooth };

/**
 * Identifies a randomized, curve-shaped particle parameter.
 */
enum class ParticleParameterId : std::uint8_t {
    InitialVelocity,
    AngularVelocity,
    OrbitVelocity,
    RadialVelocity,
    LinearAcceleration,
    RadialAcceleration,
    TangentialAcceleration,
    Damping,
    Angle,
    Scale,
    HueVariation,
    TurbulenceInfluence,
};

/**
 * Number of ParticleParameterId values.
 */
inline constexpr std::size_t particle_parameter_count = 12;

/**
 * @brief Returns the file key of a emission shape.
 */
[[nodiscard]] std::string_view
particle_emission_shape_key(ParticleEmissionShape shape) noexcept;
/**
 * @brief Parses a file key into a emission shape, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleEmissionShape>
particle_emission_shape_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a collision mode.
 */
[[nodiscard]] std::string_view
particle_collision_mode_key(ParticleCollisionMode mode) noexcept;
/**
 * @brief Parses a file key into a collision mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleCollisionMode>
particle_collision_mode_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a sub emitter mode.
 */
[[nodiscard]] std::string_view
particle_sub_emitter_mode_key(ParticleSubEmitterMode mode) noexcept;
/**
 * @brief Parses a file key into a sub emitter mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleSubEmitterMode>
particle_sub_emitter_mode_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a sprite.
 */
[[nodiscard]] std::string_view
particle_sprite_key(ParticleSprite sprite) noexcept;
/**
 * @brief Parses a file key into a sprite, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleSprite>
particle_sprite_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a billboard mode.
 */
[[nodiscard]] std::string_view
particle_billboard_key(ParticleBillboard billboard) noexcept;
/**
 * @brief Parses a file key into a billboard mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleBillboard>
particle_billboard_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a shading mode.
 */
[[nodiscard]] std::string_view
particle_shading_key(ParticleShading shading) noexcept;
/**
 * @brief Parses a file key into a shading mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleShading>
particle_shading_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a layer.
 */
[[nodiscard]] std::string_view particle_layer_key(ParticleLayer layer) noexcept;
/**
 * @brief Parses a file key into a layer, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleLayer>
particle_layer_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a field cover mode.
 */
[[nodiscard]] std::string_view
particle_field_cover_key(ParticleFieldCover cover) noexcept;
/**
 * @brief Parses a file key into a field cover mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleFieldCover>
particle_field_cover_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a blend mode.
 */
[[nodiscard]] std::string_view particle_blend_key(ParticleBlend blend) noexcept;
/**
 * @brief Parses a file key into a blend mode, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleBlend>
particle_blend_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a curve interpolation.
 */
[[nodiscard]] std::string_view particle_curve_interpolation_key(
    ParticleCurveInterpolation interpolation) noexcept;
/**
 * @brief Parses a file key into a curve interpolation, or nothing if unknown.
 */
[[nodiscard]] std::optional<ParticleCurveInterpolation>
particle_curve_interpolation_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the file key of a parameter.
 */
[[nodiscard]] std::string_view
particle_parameter_key(ParticleParameterId id) noexcept;
/**
 * @brief Returns the display label of a parameter.
 */
[[nodiscard]] std::string_view
particle_parameter_label(ParticleParameterId id) noexcept;
/**
 * @brief Parses a file key into a parameter id.
 * @param key File key.
 * @param id Receives the id on success.
 * @return Whether the key was recognized.
 */
[[nodiscard]] bool
particle_parameter_from_key(std::string_view key,
                            ParticleParameterId& id) noexcept;

/**
 * A curve sample at a normalized offset.
 */
struct ParticleCurvePoint {
    float offset{};
    float value{1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleCurvePoint&) const noexcept = default;
};

/**
 * Piecewise curve over normalized offsets; points are kept sorted by offset.
 */
struct ParticleCurve {
    ParticleCurveInterpolation interpolation{
        ParticleCurveInterpolation::Linear};
    std::vector<ParticleCurvePoint> points;

    /**
     * @brief Reports whether the curve has no points.
     */
    [[nodiscard]] bool empty() const noexcept {
        return points.empty();
    }
    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleCurve&) const noexcept = default;
};

/**
 * Linear RGB colour with alpha.
 */
struct ParticleColor {
    Color color{};
    float alpha{1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleColor&) const noexcept = default;
};

/**
 * A gradient colour at a normalized offset.
 */
struct ParticleGradientStop {
    float offset{};
    ParticleColor value{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleGradientStop&) const noexcept = default;
};

/**
 * Piecewise colour gradient over normalized offsets; stops are kept sorted by
 * offset.
 */
struct ParticleGradient {
    std::vector<ParticleGradientStop> stops;

    /**
     * @brief Reports whether the gradient has no stops.
     */
    [[nodiscard]] bool empty() const noexcept {
        return stops.empty();
    }
    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleGradient&) const noexcept = default;
};

/**
 * A value range randomized per particle and shaped by a curve over its life.
 */
struct ParticleParameter {
    float minimum{};
    float maximum{};
    ParticleCurve curve;

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleParameter&) const noexcept = default;
};

/**
 * Where and in what volume particles spawn.
 */
struct ParticleEmission {
    ParticleEmissionShape shape{ParticleEmissionShape::Point};
    Vec3 offset{};
    float sphere_radius{1.0F};
    Vec3 box_extents{1.0F, 1.0F, 1.0F};
    Vec3 ring_axis{0.0F, 1.0F, 0.0F};
    float ring_radius{1.0F};
    float ring_inner_radius{};
    float ring_height{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleEmission&) const noexcept = default;
};

/**
 * Noise-driven displacement of particles.
 */
struct ParticleTurbulence {
    bool enabled{};
    float strength{1.0F};
    float scale{4.0F};
    Vec3 speed{0.0F, 0.5F, 0.0F};
    float speed_random{0.2F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleTurbulence&) const noexcept = default;
};

/**
 * Collision response settings.
 */
struct ParticleCollision {
    ParticleCollisionMode mode{ParticleCollisionMode::Disabled};
    float friction{};
    float bounce{};
    bool use_scale{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleCollision&) const noexcept = default;
};

/**
 * Secondary effect spawned by particles.
 */
struct ParticleSubEmitter {
    ParticleSubEmitterMode mode{ParticleSubEmitterMode::Disabled};
    AssetReference effect{};
    float frequency{4.0F};
    std::uint32_t amount{1};
    bool keep_velocity{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleSubEmitter&) const noexcept = default;
};

/**
 * Appearance and lighting settings.
 */
struct ParticleDraw {
    ParticleSprite sprite{ParticleSprite::Soft};
    ParticleBillboard billboard{ParticleBillboard::Camera};
    ParticleShading shading{ParticleShading::Unlit};
    ParticleBlend blend{ParticleBlend::Alpha};
    ParticleLayer layer{ParticleLayer::Scene};
    float size{0.25F};
    float energy{1.0F};
    float emission{};
    float velocity_stretch{};
    float soft_distance{0.25F};
    float density{4.0F};
    float ambient_share{0.6F};
    float scatter_anisotropy{0.7F};
    float scatter_floor{0.1F};
    bool self_shadow{true};
    bool receive_shadows{true};
    bool cast_shadows{true};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool operator==(const ParticleDraw&) const noexcept = default;
};

/**
 * A stateless volume of particles that follows the camera, used for weather.
 */
struct ParticleField {
    bool enabled{};
    Vec3 extents{40.0F, 32.0F, 40.0F};
    float density{1.0F};
    Vec3 velocity{0.0F, -9.0F, 0.0F};
    float speed_random{0.15F};
    float size_random{};
    Vec3 sway{};
    float sway_frequency{1.0F};
    float twinkle{};
    float twinkle_rate{1.0F};
    float alpha{1.0F};
    float edge_fade{0.3F};
    float near_fade_start{0.3F};
    float near_fade_end{1.2F};
    float minimum_pixels{1.4F};
    ParticleFieldCover cover{ParticleFieldCover::Stop};
    float impact_ratio{0.1F};

    /**
     * @brief Returns the volume of the field extents in cubic meters.
     */
    [[nodiscard]] float volume() const noexcept {
        return extents.x * extents.y * extents.z;
    }
    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleField&) const noexcept = default;
};

/**
 * Settings for gas-like smoke interaction between particles.
 */
struct ParticleGas {
    bool enabled{};
    float spacing{0.8F};
    float pressure{1.5F};
    float viscosity{0.5F};
    float stir{1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool operator==(const ParticleGas&) const noexcept = default;
};

/**
 * Light emitted by an effect.
 */
struct ParticleLight {
    bool enabled{};
    Color color{1.0F, 0.6F, 0.3F};
    float energy{2.0F};
    float range{4.0F};
    float size{0.1F};
    float flicker{};
    bool shadow{true};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleLight&) const noexcept = default;
};

/**
 * A complete authored particle effect.
 */
struct ParticleEffectAsset {
    Guid id{};
    std::uint32_t amount{16};
    float lifetime{1.0F};
    bool one_shot{};
    float preprocess{};
    float explosiveness{};
    float randomness{};
    float lifetime_randomness{};
    bool local_coords{};
    ParticleEmission emission{};
    Vec3 direction{0.0F, 1.0F, 0.0F};
    float spread_degrees{45.0F};
    float flatness{};
    float inherit_velocity{};
    Vec3 gravity{0.0F, -9.8F, 0.0F};
    float wind_influence{};
    std::array<ParticleParameter, particle_parameter_count> parameters{};
    Color color{};
    ParticleGradient color_ramp;
    ParticleGradient color_initial_ramp;
    ParticleCurve alpha_curve;
    ParticleTurbulence turbulence{};
    ParticleCollision collision{};
    ParticleGas gas{};
    ParticleSubEmitter sub_emitter{};
    ParticleDraw draw{};
    ParticleField field{};
    ParticleLight light{};

    /**
     * @brief Constructs an effect with default settings and unit Scale and
     * InitialVelocity parameters.
     */
    ParticleEffectAsset();

    /**
     * @brief Returns the parameter with the given id.
     * @param id Parameter id.
     */
    [[nodiscard]] ParticleParameter& parameter(ParticleParameterId id) noexcept;
    /**
     * @brief Returns the parameter with the given id.
     * @param id Parameter id.
     */
    [[nodiscard]] const ParticleParameter&
    parameter(ParticleParameterId id) const noexcept;

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleEffectAsset&) const noexcept = default;
};

/**
 * @brief Samples a curve, clamping outside its range.
 * @param curve Curve to sample.
 * @param offset Normalized offset.
 * @return The interpolated value, or 1 for an empty curve.
 */
[[nodiscard]] float sample_particle_curve(const ParticleCurve& curve,
                                          float offset) noexcept;
/**
 * @brief Samples a gradient, clamping outside its range.
 * @param gradient Gradient to sample.
 * @param offset Normalized offset.
 * @return The interpolated colour, or default white for an empty gradient.
 */
[[nodiscard]] ParticleColor
sample_particle_gradient(const ParticleGradient& gradient,
                         float offset) noexcept;
/**
 * @brief Returns the number of particles a field holds.
 * @param field Field settings.
 * @param amount_ratio Fraction of the full density, clamped to at most 1.
 * @return The count, capped at particle_field_max_count; 0 if the field is
 * disabled.
 */
[[nodiscard]] std::uint32_t particle_field_count(const ParticleField& field,
                                                 float amount_ratio) noexcept;
/**
 * @brief Orders a curve's points by offset, keeping the order of equal offsets.
 */
void sort_particle_curve(ParticleCurve& curve);
/**
 * @brief Orders a gradient's stops by offset, keeping the order of equal
 * offsets.
 */
void sort_particle_gradient(ParticleGradient& gradient);

/**
 * @brief Serializes an effect to versioned JSON text.
 */
[[nodiscard]] std::string
write_particle_effect_text(const ParticleEffectAsset& effect);
/**
 * @brief Parses an effect from JSON text.
 * @param source JSON document text.
 * @throws std::runtime_error On malformed or incompatible documents.
 */
[[nodiscard]] ParticleEffectAsset
read_particle_effect_text(std::string_view source);
/**
 * @brief Reads an effect file and takes its id from the asset metadata sidecar.
 * @param path Path of the `.particles` file.
 */
[[nodiscard]] ParticleEffectAsset
load_particle_effect(const std::filesystem::path& path);
/**
 * @brief Writes an effect file and its metadata sidecar.
 * @param effect Effect to save.
 * @param path Destination file.
 * @param backup_directory Where a replaced file is backed up, if not empty.
 * @return The effect's asset id, created if the effect had none.
 */
Guid save_particle_effect(const ParticleEffectAsset& effect,
                          const std::filesystem::path& path,
                          const std::filesystem::path& backup_directory = {});

/**
 * @brief Checks an effect against its limits.
 * @return One message per problem; empty if the effect is valid.
 */
[[nodiscard]] std::vector<std::string>
validate_particle_effect(const ParticleEffectAsset& effect);

} // namespace voxel
