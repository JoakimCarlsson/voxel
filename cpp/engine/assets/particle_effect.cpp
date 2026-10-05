#include "assets/document_bridge.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <string>
#include <utility>
#include <voxel/particle_effect.hpp>

namespace voxel {
namespace {

/** Pairs an enumerator with its serialised key. */
template <class Enum> struct EnumName {
    Enum value;
    std::string_view key;
};

/**
 * @brief Finds the serialised key of an enumerator.
 * @param names Enumerator and key table.
 * @param value Enumerator to name.
 * @return The matching key, or the first table key when value is not listed.
 */
template <class Enum, std::size_t Count>
[[nodiscard]] std::string_view
key_of(const std::array<EnumName<Enum>, Count>& names, Enum value) noexcept {
    for (const EnumName<Enum>& name : names) {
        if (name.value == value) {
            return name.key;
        }
    }
    return names.front().key;
}

/**
 * @brief Finds the enumerator for a serialised key.
 * @param names Enumerator and key table.
 * @param key Key to look up.
 * @return The enumerator, or nullopt when the key is unknown.
 */
template <class Enum, std::size_t Count>
[[nodiscard]] std::optional<Enum>
value_of(const std::array<EnumName<Enum>, Count>& names,
         std::string_view key) noexcept {
    for (const EnumName<Enum>& name : names) {
        if (name.key == key) {
            return name.value;
        }
    }
    return std::nullopt;
}

/** Serialised keys of the emission shapes. */
constexpr std::array shape_names{
    EnumName<ParticleEmissionShape>{ParticleEmissionShape::Point, "point"},
    EnumName<ParticleEmissionShape>{ParticleEmissionShape::Sphere, "sphere"},
    EnumName<ParticleEmissionShape>{ParticleEmissionShape::SphereSurface,
                                    "sphere_surface"},
    EnumName<ParticleEmissionShape>{ParticleEmissionShape::Box, "box"},
    EnumName<ParticleEmissionShape>{ParticleEmissionShape::Ring, "ring"},
};

/** Serialised keys of the collision modes. */
constexpr std::array collision_names{
    EnumName<ParticleCollisionMode>{ParticleCollisionMode::Disabled,
                                    "disabled"},
    EnumName<ParticleCollisionMode>{ParticleCollisionMode::Rigid, "rigid"},
    EnumName<ParticleCollisionMode>{ParticleCollisionMode::HideOnContact,
                                    "hide_on_contact"},
};

/** Serialised keys of the sub emitter modes. */
constexpr std::array sub_emitter_names{
    EnumName<ParticleSubEmitterMode>{ParticleSubEmitterMode::Disabled,
                                     "disabled"},
    EnumName<ParticleSubEmitterMode>{ParticleSubEmitterMode::Constant,
                                     "constant"},
    EnumName<ParticleSubEmitterMode>{ParticleSubEmitterMode::AtEnd, "at_end"},
    EnumName<ParticleSubEmitterMode>{ParticleSubEmitterMode::AtCollision,
                                     "at_collision"},
};

/** Serialised keys of the sprites. */
constexpr std::array sprite_names{
    EnumName<ParticleSprite>{ParticleSprite::Soft, "soft"},
    EnumName<ParticleSprite>{ParticleSprite::Disc, "disc"},
    EnumName<ParticleSprite>{ParticleSprite::Smoke, "smoke"},
    EnumName<ParticleSprite>{ParticleSprite::Cube, "cube"},
    EnumName<ParticleSprite>{ParticleSprite::Streak, "streak"},
    EnumName<ParticleSprite>{ParticleSprite::Ring, "ring"},
};

/** Serialised keys of the billboard modes. */
constexpr std::array billboard_names{
    EnumName<ParticleBillboard>{ParticleBillboard::Camera, "camera"},
    EnumName<ParticleBillboard>{ParticleBillboard::Velocity, "velocity"},
    EnumName<ParticleBillboard>{ParticleBillboard::Horizontal, "horizontal"},
};

/** Serialised keys of the shading modes. */
constexpr std::array shading_names{
    EnumName<ParticleShading>{ParticleShading::Unlit, "unlit"},
    EnumName<ParticleShading>{ParticleShading::Lit, "lit"},
    EnumName<ParticleShading>{ParticleShading::Volumetric, "volumetric"},
    EnumName<ParticleShading>{ParticleShading::Analytic, "analytic"},
};

/** Serialised keys of the render layers. */
constexpr std::array layer_names{
    EnumName<ParticleLayer>{ParticleLayer::Scene, "scene"},
    EnumName<ParticleLayer>{ParticleLayer::Sharp, "sharp"},
};

/** Serialised keys of the field cover behaviours. */
constexpr std::array field_cover_names{
    EnumName<ParticleFieldCover>{ParticleFieldCover::Ignore, "ignore"},
    EnumName<ParticleFieldCover>{ParticleFieldCover::Stop, "stop"},
};

/** Serialised keys of the blend modes. */
constexpr std::array blend_names{
    EnumName<ParticleBlend>{ParticleBlend::Alpha, "alpha"},
    EnumName<ParticleBlend>{ParticleBlend::Additive, "additive"},
};

/** Serialised keys of the curve interpolation modes. */
constexpr std::array interpolation_names{
    EnumName<ParticleCurveInterpolation>{ParticleCurveInterpolation::Linear,
                                         "linear"},
    EnumName<ParticleCurveInterpolation>{ParticleCurveInterpolation::Smooth,
                                         "smooth"},
};

/** Serialised key and display label of a particle parameter. */
struct ParameterName {
    ParticleParameterId id;
    std::string_view key;
    std::string_view label;
};

/** Key and label of every particle parameter, indexed by ParticleParameterId.
 */
constexpr std::array<ParameterName, particle_parameter_count> parameter_names{{
    {ParticleParameterId::InitialVelocity, "initial_velocity",
     "Initial velocity"},
    {ParticleParameterId::AngularVelocity, "angular_velocity",
     "Angular velocity"},
    {ParticleParameterId::OrbitVelocity, "orbit_velocity", "Orbit velocity"},
    {ParticleParameterId::RadialVelocity, "radial_velocity", "Radial velocity"},
    {ParticleParameterId::LinearAcceleration, "linear_acceleration",
     "Linear acceleration"},
    {ParticleParameterId::RadialAcceleration, "radial_acceleration",
     "Radial acceleration"},
    {ParticleParameterId::TangentialAcceleration, "tangential_acceleration",
     "Tangential acceleration"},
    {ParticleParameterId::Damping, "damping", "Damping"},
    {ParticleParameterId::Angle, "angle", "Angle"},
    {ParticleParameterId::Scale, "scale", "Scale"},
    {ParticleParameterId::HueVariation, "hue_variation", "Hue variation"},
    {ParticleParameterId::TurbulenceInfluence, "turbulence_influence",
     "Turbulence influence"},
}};

/**
 * @brief Applies the smoothstep curve.
 * @param blend Normalised position in [0, 1].
 * @return Smoothed position.
 */
[[nodiscard]] float smooth_blend(float blend) noexcept {
    return blend * blend * (3.0F - (2.0F * blend));
}

} // namespace

std::string_view
particle_emission_shape_key(ParticleEmissionShape shape) noexcept {
    return key_of(shape_names, shape);
}

std::optional<ParticleEmissionShape>
particle_emission_shape_from_key(std::string_view key) noexcept {
    return value_of(shape_names, key);
}

std::string_view
particle_collision_mode_key(ParticleCollisionMode mode) noexcept {
    return key_of(collision_names, mode);
}

std::optional<ParticleCollisionMode>
particle_collision_mode_from_key(std::string_view key) noexcept {
    return value_of(collision_names, key);
}

std::string_view
particle_sub_emitter_mode_key(ParticleSubEmitterMode mode) noexcept {
    return key_of(sub_emitter_names, mode);
}

std::optional<ParticleSubEmitterMode>
particle_sub_emitter_mode_from_key(std::string_view key) noexcept {
    return value_of(sub_emitter_names, key);
}

std::string_view particle_sprite_key(ParticleSprite sprite) noexcept {
    return key_of(sprite_names, sprite);
}

std::optional<ParticleSprite>
particle_sprite_from_key(std::string_view key) noexcept {
    return value_of(sprite_names, key);
}

std::string_view particle_billboard_key(ParticleBillboard billboard) noexcept {
    return key_of(billboard_names, billboard);
}

std::optional<ParticleBillboard>
particle_billboard_from_key(std::string_view key) noexcept {
    return value_of(billboard_names, key);
}

std::string_view particle_shading_key(ParticleShading shading) noexcept {
    return key_of(shading_names, shading);
}

std::optional<ParticleShading>
particle_shading_from_key(std::string_view key) noexcept {
    return value_of(shading_names, key);
}

std::string_view particle_layer_key(ParticleLayer layer) noexcept {
    return key_of(layer_names, layer);
}

std::optional<ParticleLayer>
particle_layer_from_key(std::string_view key) noexcept {
    return value_of(layer_names, key);
}

std::string_view particle_field_cover_key(ParticleFieldCover cover) noexcept {
    return key_of(field_cover_names, cover);
}

std::optional<ParticleFieldCover>
particle_field_cover_from_key(std::string_view key) noexcept {
    return value_of(field_cover_names, key);
}

std::string_view particle_blend_key(ParticleBlend blend) noexcept {
    return key_of(blend_names, blend);
}

std::optional<ParticleBlend>
particle_blend_from_key(std::string_view key) noexcept {
    return value_of(blend_names, key);
}

std::string_view particle_curve_interpolation_key(
    ParticleCurveInterpolation interpolation) noexcept {
    return key_of(interpolation_names, interpolation);
}

std::optional<ParticleCurveInterpolation>
particle_curve_interpolation_from_key(std::string_view key) noexcept {
    return value_of(interpolation_names, key);
}

std::string_view particle_parameter_key(ParticleParameterId id) noexcept {
    return parameter_names[static_cast<std::size_t>(id)].key;
}

std::string_view particle_parameter_label(ParticleParameterId id) noexcept {
    return parameter_names[static_cast<std::size_t>(id)].label;
}

bool particle_parameter_from_key(std::string_view key,
                                 ParticleParameterId& id) noexcept {
    for (const ParameterName& name : parameter_names) {
        if (name.key == key) {
            id = name.id;
            return true;
        }
    }
    return false;
}

ParticleEffectAsset::ParticleEffectAsset() {
    parameter(ParticleParameterId::Scale) = ParticleParameter{1.0F, 1.0F, {}};
    parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{1.0F, 1.0F, {}};
}

ParticleParameter&
ParticleEffectAsset::parameter(ParticleParameterId id) noexcept {
    return parameters[static_cast<std::size_t>(id)];
}

const ParticleParameter&
ParticleEffectAsset::parameter(ParticleParameterId id) const noexcept {
    return parameters[static_cast<std::size_t>(id)];
}

float sample_particle_curve(const ParticleCurve& curve, float offset) noexcept {
    const std::vector<ParticleCurvePoint>& points = curve.points;
    if (points.empty()) {
        return 1.0F;
    }
    if (offset <= points.front().offset) {
        return points.front().value;
    }
    if (offset >= points.back().offset) {
        return points.back().value;
    }
    std::size_t upper = 1;
    while (upper < points.size() && points[upper].offset < offset) {
        ++upper;
    }
    const ParticleCurvePoint& from = points[upper - 1];
    const ParticleCurvePoint& to = points[upper];
    const float span = to.offset - from.offset;
    float blend = span > 0.0F ? (offset - from.offset) / span : 1.0F;
    if (curve.interpolation == ParticleCurveInterpolation::Smooth) {
        blend = smooth_blend(blend);
    }
    return from.value + ((to.value - from.value) * blend);
}

ParticleColor sample_particle_gradient(const ParticleGradient& gradient,
                                       float offset) noexcept {
    const std::vector<ParticleGradientStop>& stops = gradient.stops;
    if (stops.empty()) {
        return ParticleColor{};
    }
    if (offset <= stops.front().offset) {
        return stops.front().value;
    }
    if (offset >= stops.back().offset) {
        return stops.back().value;
    }
    std::size_t upper = 1;
    while (upper < stops.size() && stops[upper].offset < offset) {
        ++upper;
    }
    const ParticleGradientStop& from = stops[upper - 1];
    const ParticleGradientStop& to = stops[upper];
    const float span = to.offset - from.offset;
    const float blend = span > 0.0F ? (offset - from.offset) / span : 1.0F;
    const auto mix = [blend](float a, float b) {
        return a + ((b - a) * blend);
    };
    return ParticleColor{Color{mix(from.value.color.r, to.value.color.r),
                               mix(from.value.color.g, to.value.color.g),
                               mix(from.value.color.b, to.value.color.b)},
                         mix(from.value.alpha, to.value.alpha)};
}

void sort_particle_curve(ParticleCurve& curve) {
    std::ranges::stable_sort(curve.points, {}, &ParticleCurvePoint::offset);
}

void sort_particle_gradient(ParticleGradient& gradient) {
    std::ranges::stable_sort(gradient.stops, {}, &ParticleGradientStop::offset);
}

std::uint32_t particle_field_count(const ParticleField& field,
                                   float amount_ratio) noexcept {
    if (!field.enabled || !(amount_ratio > 0.0F) || !(field.density > 0.0F)) {
        return 0;
    }
    const float wanted = std::ceil(field.density * field.volume() *
                                   std::min(amount_ratio, 1.0F));
    return static_cast<std::uint32_t>(
        std::min(wanted, static_cast<float>(particle_field_max_count)));
}

std::string write_particle_effect_text(const ParticleEffectAsset& effect) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::ParticleEffect));
    put_particle_effect(request, effect);
    return answer_text(document_call(DocumentOp::WriteText, request));
}

ParticleEffectAsset read_particle_effect_text(std::string_view source) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::ParticleEffect));
    request.string(source);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ReadText, request);
    ByteReader reader{answer};
    return get_particle_effect(reader);
}

ParticleEffectAsset load_particle_effect(const std::filesystem::path& path) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::ParticleEffect));
    request.string(path_text(path));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Load, request);
    ByteReader reader{answer};
    return get_particle_effect(reader);
}

Guid save_particle_effect(const ParticleEffectAsset& effect,
                          const std::filesystem::path& path,
                          const std::filesystem::path& backup_directory) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::ParticleEffect));
    put_particle_effect(request, effect);
    request.string(path_text(path));
    request.string(path_text(backup_directory));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Save, request);
    ByteReader reader{answer};
    return reader.guid();
}

std::vector<std::string>
validate_particle_effect(const ParticleEffectAsset& effect) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::ParticleEffect));
    put_particle_effect(request, effect);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ValidateAsset, request);
    ByteReader reader{answer};
    return get_strings(reader);
}

} // namespace voxel
