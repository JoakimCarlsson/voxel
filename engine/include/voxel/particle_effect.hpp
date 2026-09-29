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

inline constexpr std::uint32_t particle_effect_format_version = 1;
inline constexpr std::string_view particle_effect_extension = ".particles";
inline constexpr std::uint32_t particle_effect_max_amount = 65536;
inline constexpr std::uint32_t sub_emitter_max_amount = 1024;
inline constexpr std::uint32_t particle_field_max_count = 262144;
inline constexpr float particle_field_max_extent = 256.0F;
inline constexpr float particle_field_max_density = 1024.0F;
inline constexpr std::size_t particle_field_ramp_samples = 16;
inline constexpr std::size_t particle_impact_samples = 8;
inline constexpr std::size_t particle_curve_max_points = 32;
inline constexpr std::size_t particle_gradient_max_stops = 16;

enum class ParticleEmissionShape : std::uint8_t {
    Point,
    Sphere,
    SphereSurface,
    Box,
    Ring
};

enum class ParticleCollisionMode : std::uint8_t {
    Disabled,
    Rigid,
    HideOnContact
};

enum class ParticleSubEmitterMode : std::uint8_t {
    Disabled,
    Constant,
    AtEnd,
    AtCollision
};

enum class ParticleSprite : std::uint8_t {
    Soft,
    Disc,
    Smoke,
    Cube,
    Streak,
    Ring
};

enum class ParticleBillboard : std::uint8_t { Camera, Velocity, Horizontal };

enum class ParticleShading : std::uint8_t { Unlit, Lit, Volumetric, Analytic };

enum class ParticleLayer : std::uint8_t { Scene, Sharp };

enum class ParticleFieldCover : std::uint8_t { Ignore, Stop };

enum class ParticleBlend : std::uint8_t { Alpha, Additive };

enum class ParticleCurveInterpolation : std::uint8_t { Linear, Smooth };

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

inline constexpr std::size_t particle_parameter_count = 12;

[[nodiscard]] std::string_view
particle_emission_shape_key(ParticleEmissionShape shape) noexcept;
[[nodiscard]] std::optional<ParticleEmissionShape>
particle_emission_shape_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_collision_mode_key(ParticleCollisionMode mode) noexcept;
[[nodiscard]] std::optional<ParticleCollisionMode>
particle_collision_mode_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_sub_emitter_mode_key(ParticleSubEmitterMode mode) noexcept;
[[nodiscard]] std::optional<ParticleSubEmitterMode>
particle_sub_emitter_mode_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_sprite_key(ParticleSprite sprite) noexcept;
[[nodiscard]] std::optional<ParticleSprite>
particle_sprite_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_billboard_key(ParticleBillboard billboard) noexcept;
[[nodiscard]] std::optional<ParticleBillboard>
particle_billboard_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_shading_key(ParticleShading shading) noexcept;
[[nodiscard]] std::optional<ParticleShading>
particle_shading_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view particle_layer_key(ParticleLayer layer) noexcept;
[[nodiscard]] std::optional<ParticleLayer>
particle_layer_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_field_cover_key(ParticleFieldCover cover) noexcept;
[[nodiscard]] std::optional<ParticleFieldCover>
particle_field_cover_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view particle_blend_key(ParticleBlend blend) noexcept;
[[nodiscard]] std::optional<ParticleBlend>
particle_blend_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view particle_curve_interpolation_key(
    ParticleCurveInterpolation interpolation) noexcept;
[[nodiscard]] std::optional<ParticleCurveInterpolation>
particle_curve_interpolation_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
particle_parameter_key(ParticleParameterId id) noexcept;
[[nodiscard]] std::string_view
particle_parameter_label(ParticleParameterId id) noexcept;
[[nodiscard]] bool
particle_parameter_from_key(std::string_view key,
                            ParticleParameterId& id) noexcept;

struct ParticleCurvePoint {
    float offset{};
    float value{1.0F};

    [[nodiscard]] bool
    operator==(const ParticleCurvePoint&) const noexcept = default;
};

struct ParticleCurve {
    ParticleCurveInterpolation interpolation{
        ParticleCurveInterpolation::Linear};
    std::vector<ParticleCurvePoint> points;

    [[nodiscard]] bool empty() const noexcept {
        return points.empty();
    }
    [[nodiscard]] bool
    operator==(const ParticleCurve&) const noexcept = default;
};

struct ParticleColor {
    Color color{};
    float alpha{1.0F};

    [[nodiscard]] bool
    operator==(const ParticleColor&) const noexcept = default;
};

struct ParticleGradientStop {
    float offset{};
    ParticleColor value{};

    [[nodiscard]] bool
    operator==(const ParticleGradientStop&) const noexcept = default;
};

struct ParticleGradient {
    std::vector<ParticleGradientStop> stops;

    [[nodiscard]] bool empty() const noexcept {
        return stops.empty();
    }
    [[nodiscard]] bool
    operator==(const ParticleGradient&) const noexcept = default;
};

struct ParticleParameter {
    float minimum{};
    float maximum{};
    ParticleCurve curve;

    [[nodiscard]] bool
    operator==(const ParticleParameter&) const noexcept = default;
};

struct ParticleEmission {
    ParticleEmissionShape shape{ParticleEmissionShape::Point};
    Vec3 offset{};
    float sphere_radius{1.0F};
    Vec3 box_extents{1.0F, 1.0F, 1.0F};
    Vec3 ring_axis{0.0F, 1.0F, 0.0F};
    float ring_radius{1.0F};
    float ring_inner_radius{};
    float ring_height{};

    [[nodiscard]] bool
    operator==(const ParticleEmission&) const noexcept = default;
};

struct ParticleTurbulence {
    bool enabled{};
    float strength{1.0F};
    float scale{4.0F};
    Vec3 speed{0.0F, 0.5F, 0.0F};
    float speed_random{0.2F};

    [[nodiscard]] bool
    operator==(const ParticleTurbulence&) const noexcept = default;
};

struct ParticleCollision {
    ParticleCollisionMode mode{ParticleCollisionMode::Disabled};
    float friction{};
    float bounce{};
    bool use_scale{};

    [[nodiscard]] bool
    operator==(const ParticleCollision&) const noexcept = default;
};

struct ParticleSubEmitter {
    ParticleSubEmitterMode mode{ParticleSubEmitterMode::Disabled};
    AssetReference effect{};
    float frequency{4.0F};
    std::uint32_t amount{1};
    bool keep_velocity{};

    [[nodiscard]] bool
    operator==(const ParticleSubEmitter&) const noexcept = default;
};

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

    [[nodiscard]] bool operator==(const ParticleDraw&) const noexcept = default;
};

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

    [[nodiscard]] float volume() const noexcept {
        return extents.x * extents.y * extents.z;
    }
    [[nodiscard]] bool
    operator==(const ParticleField&) const noexcept = default;
};

struct ParticleGas {
    bool enabled{};
    float spacing{0.8F};
    float pressure{1.5F};
    float viscosity{0.5F};
    float stir{1.0F};

    [[nodiscard]] bool operator==(const ParticleGas&) const noexcept = default;
};

struct ParticleLight {
    bool enabled{};
    Color color{1.0F, 0.6F, 0.3F};
    float energy{2.0F};
    float range{4.0F};
    float size{0.1F};
    float flicker{};
    bool shadow{true};

    [[nodiscard]] bool
    operator==(const ParticleLight&) const noexcept = default;
};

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

    ParticleEffectAsset();

    [[nodiscard]] ParticleParameter& parameter(ParticleParameterId id) noexcept;
    [[nodiscard]] const ParticleParameter&
    parameter(ParticleParameterId id) const noexcept;

    [[nodiscard]] bool
    operator==(const ParticleEffectAsset&) const noexcept = default;
};

[[nodiscard]] float sample_particle_curve(const ParticleCurve& curve,
                                          float offset) noexcept;
[[nodiscard]] ParticleColor
sample_particle_gradient(const ParticleGradient& gradient,
                         float offset) noexcept;
[[nodiscard]] std::uint32_t particle_field_count(const ParticleField& field,
                                                 float amount_ratio) noexcept;
void sort_particle_curve(ParticleCurve& curve);
void sort_particle_gradient(ParticleGradient& gradient);

[[nodiscard]] std::string
write_particle_effect_text(const ParticleEffectAsset& effect);
[[nodiscard]] ParticleEffectAsset
read_particle_effect_text(std::string_view source);
[[nodiscard]] ParticleEffectAsset
load_particle_effect(const std::filesystem::path& path);
Guid save_particle_effect(const ParticleEffectAsset& effect,
                          const std::filesystem::path& path,
                          const std::filesystem::path& backup_directory = {});

[[nodiscard]] std::vector<std::string>
validate_particle_effect(const ParticleEffectAsset& effect);

} // namespace voxel
