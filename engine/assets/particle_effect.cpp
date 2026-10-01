#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/particle_effect.hpp>

namespace voxel {
namespace {

constexpr const char* particle_effect_format = "voxel.particles";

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

/**
 * @brief Reads an enumerator stored as a key string.
 * @param source JSON object holding the field.
 * @param field Field name.
 * @param fallback Result when the field is absent.
 * @param names Enumerator and key table.
 * @return The parsed enumerator.
 * @throws std::runtime_error When the field is present but not a known key.
 */
template <class Enum, std::size_t Count>
[[nodiscard]] Enum read_enum(const json::Value& source, std::string_view field,
                             Enum fallback,
                             const std::array<EnumName<Enum>, Count>& names) {
    const json::Value* value = source.find(field);
    if (value == nullptr) {
        return fallback;
    }
    const std::string text =
        value->is(json::Kind::String) ? value->as_string() : std::string{};
    const std::optional<Enum> parsed = value_of(names, text);
    if (!parsed.has_value()) {
        throw std::runtime_error{"unknown " + std::string{field} + " \"" +
                                 text + "\""};
    }
    return *parsed;
}

/** Default and upper limit for a count read from JSON. */
struct CountRange {
    std::uint32_t fallback{};
    std::uint32_t limit{};
};

/**
 * @brief Reads a non-negative integer count.
 * @param source JSON object holding the field.
 * @param field Field name.
 * @param range Fallback for an absent field and the limit.
 * @return The count; negative or non-numeric values give zero and values above
 * the limit give limit + 1 so validation can reject them.
 */
[[nodiscard]] std::uint32_t count_of(const json::Value& source,
                                     std::string_view field, CountRange range) {
    const double value = source.number_or(field, range.fallback);
    if (!(value >= 0.0)) {
        return 0;
    }
    return static_cast<std::uint32_t>(
        std::min(value, static_cast<double>(range.limit) + 1.0));
}

/**
 * @brief Tests that a value lies in a closed interval.
 * @param value Value to test.
 * @param low Lower bound.
 * @param high Upper bound.
 * @return True when low <= value <= high.
 */
[[nodiscard]] bool inside(float value, float low, float high) noexcept {
    return value >= low && value <= high;
}

/**
 * @brief Tests that a value lies in [0, 1].
 * @param value Value to test.
 * @return True when the value is within the unit interval.
 */
[[nodiscard]] bool fraction(float value) noexcept {
    return value >= 0.0F && value <= 1.0F;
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
 * @brief Checks that a document is a supported voxel.particles effect.
 * @param document Parsed effect document.
 * @throws std::runtime_error When the format name or version does not match.
 */
void expect_format(const json::Value& document) {
    const std::string found = document.string_or("format", {});
    if (found != particle_effect_format) {
        throw std::runtime_error{"not a voxel.particles effect (found \"" +
                                 found + "\")"};
    }
    const auto version =
        static_cast<std::uint32_t>(document.number_or("format_version", 0));
    if (version != particle_effect_format_version) {
        throw std::runtime_error{
            "voxel.particles format version " + std::to_string(version) +
            " is not supported; version " +
            std::to_string(particle_effect_format_version) + " is required"};
    }
}

/**
 * @brief Serialises a curve.
 * @param curve Curve to write.
 * @return JSON object with the interpolation key and [offset, value] points.
 */
[[nodiscard]] json::Value write_curve(const ParticleCurve& curve) {
    json::Value points = json::Value::array();
    for (const ParticleCurvePoint& point : curve.points) {
        json::Value row = json::Value::array();
        row.push(json::Value::number(point.offset));
        row.push(json::Value::number(point.value));
        points.push(std::move(row));
    }
    json::Value result = json::Value::object();
    result.set("interpolation",
               json::Value::text(std::string{
                   particle_curve_interpolation_key(curve.interpolation)}));
    result.set("points", std::move(points));
    return result;
}

/**
 * @brief Parses a curve and sorts its points by offset.
 * @param source JSON object, or null for an empty curve.
 * @return The curve.
 * @throws std::runtime_error When the interpolation key is unknown.
 */
[[nodiscard]] ParticleCurve read_curve(const json::Value* source) {
    ParticleCurve curve;
    if (source == nullptr || !source->is(json::Kind::Object)) {
        return curve;
    }
    curve.interpolation =
        read_enum(*source, "interpolation", ParticleCurveInterpolation::Linear,
                  interpolation_names);
    if (const json::Value* points = source->find("points");
        points != nullptr && points->is(json::Kind::Array)) {
        for (const json::Value& row : points->items()) {
            const std::vector<float> pair = read_numbers(&row, 2);
            curve.points.push_back(ParticleCurvePoint{pair[0], pair[1]});
        }
    }
    sort_particle_curve(curve);
    return curve;
}

/**
 * @brief Serialises a gradient.
 * @param gradient Gradient to write.
 * @return JSON array of stops with offset, color and alpha.
 */
[[nodiscard]] json::Value write_gradient(const ParticleGradient& gradient) {
    json::Value stops = json::Value::array();
    for (const ParticleGradientStop& stop : gradient.stops) {
        json::Value row = json::Value::object();
        row.set("offset", json::Value::number(stop.offset));
        row.set("color", write_color(stop.value.color));
        row.set("alpha", json::Value::number(stop.value.alpha));
        stops.push(std::move(row));
    }
    return stops;
}

/**
 * @brief Parses a gradient and sorts its stops by offset.
 * @param source JSON array of stops, or null for an empty gradient.
 * @return The gradient.
 */
[[nodiscard]] ParticleGradient read_gradient(const json::Value* source) {
    ParticleGradient gradient;
    if (source == nullptr || !source->is(json::Kind::Array)) {
        return gradient;
    }
    for (const json::Value& row : source->items()) {
        ParticleGradientStop stop;
        stop.offset = static_cast<float>(row.number_or("offset", 0.0));
        stop.value.color = read_color(row.find("color"));
        stop.value.alpha = static_cast<float>(row.number_or("alpha", 1.0));
        gradient.stops.push_back(stop);
    }
    sort_particle_gradient(gradient);
    return gradient;
}

/**
 * @brief Serialises a randomised particle parameter.
 * @param parameter Parameter to write.
 * @return JSON object with minimum, maximum and curve.
 */
[[nodiscard]] json::Value write_parameter(const ParticleParameter& parameter) {
    json::Value result = json::Value::object();
    result.set("minimum", json::Value::number(parameter.minimum));
    result.set("maximum", json::Value::number(parameter.maximum));
    result.set("curve", write_curve(parameter.curve));
    return result;
}

/**
 * @brief Parses a randomised particle parameter.
 * @param source JSON object, or null to keep the base.
 * @param base Value returned when source is absent and fallback for absent
 * bounds.
 * @return The parameter.
 */
[[nodiscard]] ParticleParameter read_parameter(const json::Value* source,
                                               const ParticleParameter& base) {
    if (source == nullptr || !source->is(json::Kind::Object)) {
        return base;
    }
    ParticleParameter parameter;
    parameter.minimum =
        static_cast<float>(source->number_or("minimum", base.minimum));
    parameter.maximum =
        static_cast<float>(source->number_or("maximum", base.maximum));
    parameter.curve = read_curve(source->find("curve"));
    return parameter;
}

/**
 * @brief Reads a numeric field as float.
 * @param source JSON object holding the field.
 * @param key Field name.
 * @param fallback Result when the field is absent.
 * @return The field value.
 */
[[nodiscard]] float number_of(const json::Value& source, std::string_view key,
                              float fallback) {
    return static_cast<float>(source.number_or(key, fallback));
}

/**
 * @brief Reads a vector field.
 * @param source JSON object holding the field.
 * @param key Field name.
 * @param fallback Result when the field is absent.
 * @return The field value.
 */
[[nodiscard]] Vec3 vec3_of(const json::Value& source, std::string_view key,
                           Vec3 fallback) {
    const json::Value* value = source.find(key);
    return value != nullptr ? read_vec3(value) : fallback;
}

/**
 * @brief Serialises the emission volume.
 * @param emission Emission settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_emission(const ParticleEmission& emission) {
    json::Value result = json::Value::object();
    result.set("shape", json::Value::text(std::string{
                            particle_emission_shape_key(emission.shape)}));
    result.set("offset", write_vec3(emission.offset));
    result.set("sphere_radius", json::Value::number(emission.sphere_radius));
    result.set("box_extents", write_vec3(emission.box_extents));
    result.set("ring_axis", write_vec3(emission.ring_axis));
    result.set("ring_radius", json::Value::number(emission.ring_radius));
    result.set("ring_inner_radius",
               json::Value::number(emission.ring_inner_radius));
    result.set("ring_height", json::Value::number(emission.ring_height));
    return result;
}

/**
 * @brief Parses the emission volume.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 * @throws std::runtime_error When the shape key is unknown.
 */
[[nodiscard]] ParticleEmission read_emission(const json::Value* source) {
    ParticleEmission emission;
    if (source == nullptr) {
        return emission;
    }
    emission.shape =
        read_enum(*source, "shape", ParticleEmissionShape::Point, shape_names);
    emission.offset = vec3_of(*source, "offset", emission.offset);
    emission.sphere_radius =
        number_of(*source, "sphere_radius", emission.sphere_radius);
    emission.box_extents =
        vec3_of(*source, "box_extents", emission.box_extents);
    emission.ring_axis = vec3_of(*source, "ring_axis", emission.ring_axis);
    emission.ring_radius =
        number_of(*source, "ring_radius", emission.ring_radius);
    emission.ring_inner_radius =
        number_of(*source, "ring_inner_radius", emission.ring_inner_radius);
    emission.ring_height =
        number_of(*source, "ring_height", emission.ring_height);
    return emission;
}

/**
 * @brief Serialises turbulence settings.
 * @param turbulence Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value
write_turbulence(const ParticleTurbulence& turbulence) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(turbulence.enabled));
    result.set("strength", json::Value::number(turbulence.strength));
    result.set("scale", json::Value::number(turbulence.scale));
    result.set("speed", write_vec3(turbulence.speed));
    result.set("speed_random", json::Value::number(turbulence.speed_random));
    return result;
}

/**
 * @brief Parses turbulence settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 */
[[nodiscard]] ParticleTurbulence read_turbulence(const json::Value* source) {
    ParticleTurbulence turbulence;
    if (source == nullptr) {
        return turbulence;
    }
    turbulence.enabled = source->bool_or("enabled", false);
    turbulence.strength = number_of(*source, "strength", turbulence.strength);
    turbulence.scale = number_of(*source, "scale", turbulence.scale);
    turbulence.speed = vec3_of(*source, "speed", turbulence.speed);
    turbulence.speed_random =
        number_of(*source, "speed_random", turbulence.speed_random);
    return turbulence;
}

/**
 * @brief Serialises collision settings.
 * @param collision Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_collision(const ParticleCollision& collision) {
    json::Value result = json::Value::object();
    result.set("mode", json::Value::text(std::string{
                           particle_collision_mode_key(collision.mode)}));
    result.set("friction", json::Value::number(collision.friction));
    result.set("bounce", json::Value::number(collision.bounce));
    result.set("use_scale", json::Value::boolean(collision.use_scale));
    return result;
}

/**
 * @brief Parses collision settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 * @throws std::runtime_error When the mode key is unknown.
 */
[[nodiscard]] ParticleCollision read_collision(const json::Value* source) {
    ParticleCollision collision;
    if (source == nullptr) {
        return collision;
    }
    collision.mode = read_enum(*source, "mode", ParticleCollisionMode::Disabled,
                               collision_names);
    collision.friction = number_of(*source, "friction", collision.friction);
    collision.bounce = number_of(*source, "bounce", collision.bounce);
    collision.use_scale = source->bool_or("use_scale", false);
    return collision;
}

/**
 * @brief Serialises sub emitter settings.
 * @param sub_emitter Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value
write_sub_emitter(const ParticleSubEmitter& sub_emitter) {
    json::Value result = json::Value::object();
    result.set("mode", json::Value::text(std::string{
                           particle_sub_emitter_mode_key(sub_emitter.mode)}));
    result.set("effect", write_asset_reference(sub_emitter.effect));
    result.set("frequency", json::Value::number(sub_emitter.frequency));
    result.set("amount", json::Value::number(sub_emitter.amount));
    result.set("keep_velocity",
               json::Value::boolean(sub_emitter.keep_velocity));
    return result;
}

/**
 * @brief Parses sub emitter settings.
 * @param source JSON object, or null for defaults.
 * @return The settings; an out-of-range amount is kept over the limit so
 * validation reports it.
 * @throws std::runtime_error When the mode key is unknown.
 */
[[nodiscard]] ParticleSubEmitter read_sub_emitter(const json::Value* source) {
    ParticleSubEmitter sub_emitter;
    if (source == nullptr) {
        return sub_emitter;
    }
    sub_emitter.mode = read_enum(
        *source, "mode", ParticleSubEmitterMode::Disabled, sub_emitter_names);
    sub_emitter.effect = read_asset_reference(source->find("effect"));
    sub_emitter.frequency =
        number_of(*source, "frequency", sub_emitter.frequency);
    sub_emitter.amount =
        count_of(*source, "amount", CountRange{1, sub_emitter_max_amount});
    sub_emitter.keep_velocity = source->bool_or("keep_velocity", false);
    return sub_emitter;
}

/**
 * @brief Serialises drawing settings.
 * @param draw Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_draw(const ParticleDraw& draw) {
    json::Value result = json::Value::object();
    result.set("sprite", json::Value::text(
                             std::string{particle_sprite_key(draw.sprite)}));
    result.set("billboard", json::Value::text(std::string{
                                particle_billboard_key(draw.billboard)}));
    result.set("shading", json::Value::text(
                              std::string{particle_shading_key(draw.shading)}));
    result.set("blend",
               json::Value::text(std::string{particle_blend_key(draw.blend)}));
    result.set("layer",
               json::Value::text(std::string{particle_layer_key(draw.layer)}));
    result.set("size", json::Value::number(draw.size));
    result.set("energy", json::Value::number(draw.energy));
    result.set("emission", json::Value::number(draw.emission));
    result.set("velocity_stretch", json::Value::number(draw.velocity_stretch));
    result.set("soft_distance", json::Value::number(draw.soft_distance));
    result.set("density", json::Value::number(draw.density));
    result.set("ambient_share", json::Value::number(draw.ambient_share));
    result.set("scatter_anisotropy",
               json::Value::number(draw.scatter_anisotropy));
    result.set("scatter_floor", json::Value::number(draw.scatter_floor));
    result.set("self_shadow", json::Value::boolean(draw.self_shadow));
    result.set("receive_shadows", json::Value::boolean(draw.receive_shadows));
    result.set("cast_shadows", json::Value::boolean(draw.cast_shadows));
    return result;
}

/**
 * @brief Parses drawing settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 * @throws std::runtime_error When an enumeration key is unknown.
 */
[[nodiscard]] ParticleDraw read_draw(const json::Value* source) {
    ParticleDraw draw;
    if (source == nullptr) {
        return draw;
    }
    draw.sprite =
        read_enum(*source, "sprite", ParticleSprite::Soft, sprite_names);
    draw.billboard = read_enum(*source, "billboard", ParticleBillboard::Camera,
                               billboard_names);
    draw.shading =
        read_enum(*source, "shading", ParticleShading::Unlit, shading_names);
    draw.blend = read_enum(*source, "blend", ParticleBlend::Alpha, blend_names);
    draw.layer = read_enum(*source, "layer", ParticleLayer::Scene, layer_names);
    draw.size = number_of(*source, "size", draw.size);
    draw.energy = number_of(*source, "energy", draw.energy);
    draw.emission = number_of(*source, "emission", draw.emission);
    draw.velocity_stretch =
        number_of(*source, "velocity_stretch", draw.velocity_stretch);
    draw.soft_distance =
        number_of(*source, "soft_distance", draw.soft_distance);
    draw.density = number_of(*source, "density", draw.density);
    draw.ambient_share =
        number_of(*source, "ambient_share", draw.ambient_share);
    draw.scatter_anisotropy =
        number_of(*source, "scatter_anisotropy", draw.scatter_anisotropy);
    draw.scatter_floor =
        number_of(*source, "scatter_floor", draw.scatter_floor);
    draw.self_shadow = source->bool_or("self_shadow", draw.self_shadow);
    draw.receive_shadows =
        source->bool_or("receive_shadows", draw.receive_shadows);
    draw.cast_shadows = source->bool_or("cast_shadows", draw.cast_shadows);
    return draw;
}

/**
 * @brief Serialises particle field settings.
 * @param field Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_field(const ParticleField& field) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(field.enabled));
    result.set("extents", write_vec3(field.extents));
    result.set("density", json::Value::number(field.density));
    result.set("velocity", write_vec3(field.velocity));
    result.set("speed_random", json::Value::number(field.speed_random));
    result.set("size_random", json::Value::number(field.size_random));
    result.set("sway", write_vec3(field.sway));
    result.set("sway_frequency", json::Value::number(field.sway_frequency));
    result.set("twinkle", json::Value::number(field.twinkle));
    result.set("twinkle_rate", json::Value::number(field.twinkle_rate));
    result.set("alpha", json::Value::number(field.alpha));
    result.set("edge_fade", json::Value::number(field.edge_fade));
    result.set("near_fade_start", json::Value::number(field.near_fade_start));
    result.set("near_fade_end", json::Value::number(field.near_fade_end));
    result.set("minimum_pixels", json::Value::number(field.minimum_pixels));
    result.set("cover", json::Value::text(std::string{
                            particle_field_cover_key(field.cover)}));
    result.set("impact_ratio", json::Value::number(field.impact_ratio));
    return result;
}

/**
 * @brief Parses particle field settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 * @throws std::runtime_error When the cover key is unknown.
 */
[[nodiscard]] ParticleField read_field(const json::Value* source) {
    ParticleField field;
    if (source == nullptr) {
        return field;
    }
    field.enabled = source->bool_or("enabled", false);
    field.extents = vec3_of(*source, "extents", field.extents);
    field.density = number_of(*source, "density", field.density);
    field.velocity = vec3_of(*source, "velocity", field.velocity);
    field.speed_random = number_of(*source, "speed_random", field.speed_random);
    field.size_random = number_of(*source, "size_random", field.size_random);
    field.sway = vec3_of(*source, "sway", field.sway);
    field.sway_frequency =
        number_of(*source, "sway_frequency", field.sway_frequency);
    field.twinkle = number_of(*source, "twinkle", field.twinkle);
    field.twinkle_rate = number_of(*source, "twinkle_rate", field.twinkle_rate);
    field.alpha = number_of(*source, "alpha", field.alpha);
    field.edge_fade = number_of(*source, "edge_fade", field.edge_fade);
    field.near_fade_start =
        number_of(*source, "near_fade_start", field.near_fade_start);
    field.near_fade_end =
        number_of(*source, "near_fade_end", field.near_fade_end);
    field.minimum_pixels =
        number_of(*source, "minimum_pixels", field.minimum_pixels);
    field.cover = read_enum(*source, "cover", ParticleFieldCover::Stop,
                            field_cover_names);
    field.impact_ratio = number_of(*source, "impact_ratio", field.impact_ratio);
    return field;
}

/**
 * @brief Serialises gas settings.
 * @param gas Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_gas(const ParticleGas& gas) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(gas.enabled));
    result.set("spacing", json::Value::number(gas.spacing));
    result.set("pressure", json::Value::number(gas.pressure));
    result.set("viscosity", json::Value::number(gas.viscosity));
    result.set("stir", json::Value::number(gas.stir));
    return result;
}

/**
 * @brief Parses gas settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 */
[[nodiscard]] ParticleGas read_gas(const json::Value* source) {
    ParticleGas gas;
    if (source == nullptr) {
        return gas;
    }
    gas.enabled = source->bool_or("enabled", false);
    gas.spacing = number_of(*source, "spacing", gas.spacing);
    gas.pressure = number_of(*source, "pressure", gas.pressure);
    gas.viscosity = number_of(*source, "viscosity", gas.viscosity);
    gas.stir = number_of(*source, "stir", gas.stir);
    return gas;
}

/**
 * @brief Serialises particle light settings.
 * @param light Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_light(const ParticleLight& light) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(light.enabled));
    result.set("color", write_color(light.color));
    result.set("energy", json::Value::number(light.energy));
    result.set("range", json::Value::number(light.range));
    result.set("size", json::Value::number(light.size));
    result.set("flicker", json::Value::number(light.flicker));
    result.set("shadow", json::Value::boolean(light.shadow));
    return result;
}

/**
 * @brief Parses particle light settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 */
[[nodiscard]] ParticleLight read_light(const json::Value* source) {
    ParticleLight light;
    if (source == nullptr) {
        return light;
    }
    light.enabled = source->bool_or("enabled", false);
    if (const json::Value* color = source->find("color"); color != nullptr) {
        light.color = read_color(color);
    }
    light.energy = number_of(*source, "energy", light.energy);
    light.range = number_of(*source, "range", light.range);
    light.size = number_of(*source, "size", light.size);
    light.flicker = number_of(*source, "flicker", light.flicker);
    light.shadow = source->bool_or("shadow", light.shadow);
    return light;
}

/**
 * @brief Applies the smoothstep curve.
 * @param blend Normalised position in [0, 1].
 * @return Smoothed position.
 */
[[nodiscard]] float smooth_blend(float blend) noexcept {
    return blend * blend * (3.0F - (2.0F * blend));
}

/**
 * @brief Tests that a value is neither infinite nor NaN.
 * @param value Value to test.
 * @return True when the value is finite.
 */
[[nodiscard]] bool finite(float value) noexcept {
    return std::isfinite(value);
}

/**
 * @brief Validates a curve's point count, offsets and values.
 * @param curve Curve to check.
 * @param name Name used in messages.
 * @param problems Receives at most one message per kind of fault.
 */
void check_curve(const ParticleCurve& curve, std::string_view name,
                 std::vector<std::string>& problems) {
    if (curve.points.size() > particle_curve_max_points) {
        problems.push_back(std::string{name} + " has more than " +
                           std::to_string(particle_curve_max_points) +
                           " points");
    }
    for (const ParticleCurvePoint& point : curve.points) {
        if (point.offset < 0.0F || point.offset > 1.0F) {
            problems.push_back(std::string{name} +
                               " has a point outside the lifetime [0, 1]");
            return;
        }
        if (!finite(point.value)) {
            problems.push_back(std::string{name} + " has a non-finite value");
            return;
        }
    }
}

/**
 * @brief Validates a gradient's stop count and offsets.
 * @param gradient Gradient to check.
 * @param name Name used in messages.
 * @param problems Receives a message per kind of fault.
 */
void check_gradient(const ParticleGradient& gradient, std::string_view name,
                    std::vector<std::string>& problems) {
    if (gradient.stops.size() > particle_gradient_max_stops) {
        problems.push_back(std::string{name} + " has more than " +
                           std::to_string(particle_gradient_max_stops) +
                           " stops");
    }
    for (const ParticleGradientStop& stop : gradient.stops) {
        if (stop.offset < 0.0F || stop.offset > 1.0F) {
            problems.push_back(std::string{name} +
                               " has a stop outside [0, 1]");
            return;
        }
    }
}

/**
 * @brief Validates the field settings of an effect; a disabled field is not
 * checked.
 * @param effect Effect to check.
 * @param problems Receives a message per violated limit.
 */
void check_field(const ParticleEffectAsset& effect,
                 std::vector<std::string>& problems) {
    const ParticleField& field = effect.field;
    if (!field.enabled) {
        return;
    }
    for (const float extent :
         {field.extents.x, field.extents.y, field.extents.z}) {
        if (!inside(extent, 1.0F, particle_field_max_extent)) {
            problems.push_back(
                "field extents must lie in [1, " +
                std::to_string(static_cast<int>(particle_field_max_extent)) +
                "]");
            break;
        }
    }
    if (!(field.density > 0.0F) || field.density > particle_field_max_density) {
        problems.push_back(
            "field density must lie in (0, " +
            std::to_string(static_cast<int>(particle_field_max_density)) + "]");
    }
    for (const auto& [name, value] :
         {std::pair{"field speed_random", field.speed_random},
          std::pair{"field size_random", field.size_random},
          std::pair{"field twinkle", field.twinkle},
          std::pair{"field alpha", field.alpha},
          std::pair{"field edge_fade", field.edge_fade},
          std::pair{"field impact_ratio", field.impact_ratio}}) {
        if (!fraction(value)) {
            problems.push_back(std::string{name} + " must lie in [0, 1]");
        }
    }
    if (field.sway_frequency < 0.0F || field.twinkle_rate < 0.0F ||
        field.minimum_pixels < 0.0F || field.near_fade_start < 0.0F ||
        field.near_fade_end < field.near_fade_start) {
        problems.emplace_back(
            "field frequencies, pixel width and near fade must not be "
            "negative and the near fade must end after it starts");
    }
    if (field.sway.x < 0.0F || field.sway.y < 0.0F || field.sway.z < 0.0F) {
        problems.emplace_back("field sway must not be negative");
    }
    if (!(length(field.velocity) < 200.0F)) {
        problems.emplace_back("field velocity must stay under 200 m/s");
    }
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
    json::Value parameters = json::Value::object();
    for (const ParameterName& name : parameter_names) {
        parameters.set(std::string{name.key},
                       write_parameter(effect.parameter(name.id)));
    }
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(particle_effect_format));
    document.set("format_version",
                 json::Value::number(particle_effect_format_version));
    document.set("amount", json::Value::number(effect.amount));
    document.set("lifetime", json::Value::number(effect.lifetime));
    document.set("one_shot", json::Value::boolean(effect.one_shot));
    document.set("preprocess", json::Value::number(effect.preprocess));
    document.set("explosiveness", json::Value::number(effect.explosiveness));
    document.set("randomness", json::Value::number(effect.randomness));
    document.set("lifetime_randomness",
                 json::Value::number(effect.lifetime_randomness));
    document.set("local_coords", json::Value::boolean(effect.local_coords));
    document.set("emission", write_emission(effect.emission));
    document.set("direction", write_vec3(effect.direction));
    document.set("spread_degrees", json::Value::number(effect.spread_degrees));
    document.set("flatness", json::Value::number(effect.flatness));
    document.set("inherit_velocity",
                 json::Value::number(effect.inherit_velocity));
    document.set("gravity", write_vec3(effect.gravity));
    document.set("wind_influence", json::Value::number(effect.wind_influence));
    document.set("parameters", std::move(parameters));
    document.set("color", write_color(effect.color));
    document.set("color_ramp", write_gradient(effect.color_ramp));
    document.set("color_initial_ramp",
                 write_gradient(effect.color_initial_ramp));
    document.set("alpha_curve", write_curve(effect.alpha_curve));
    document.set("turbulence", write_turbulence(effect.turbulence));
    document.set("collision", write_collision(effect.collision));
    document.set("gas", write_gas(effect.gas));
    document.set("sub_emitter", write_sub_emitter(effect.sub_emitter));
    document.set("draw", write_draw(effect.draw));
    document.set("field", write_field(effect.field));
    document.set("light", write_light(effect.light));
    return json::write(document);
}

ParticleEffectAsset read_particle_effect_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document);
    ParticleEffectAsset effect;
    effect.amount =
        count_of(document, "amount",
                 CountRange{effect.amount, particle_effect_max_amount});
    effect.lifetime = number_of(document, "lifetime", effect.lifetime);
    effect.one_shot = document.bool_or("one_shot", false);
    effect.preprocess = number_of(document, "preprocess", effect.preprocess);
    effect.explosiveness =
        number_of(document, "explosiveness", effect.explosiveness);
    effect.randomness = number_of(document, "randomness", effect.randomness);
    effect.lifetime_randomness =
        number_of(document, "lifetime_randomness", effect.lifetime_randomness);
    effect.local_coords = document.bool_or("local_coords", false);
    effect.emission = read_emission(document.find("emission"));
    effect.direction = vec3_of(document, "direction", effect.direction);
    effect.spread_degrees =
        number_of(document, "spread_degrees", effect.spread_degrees);
    effect.flatness = number_of(document, "flatness", effect.flatness);
    effect.inherit_velocity =
        number_of(document, "inherit_velocity", effect.inherit_velocity);
    effect.gravity = vec3_of(document, "gravity", effect.gravity);
    effect.wind_influence =
        number_of(document, "wind_influence", effect.wind_influence);
    const json::Value* parameters = document.find("parameters");
    for (const ParameterName& name : parameter_names) {
        const json::Value* entry =
            parameters != nullptr ? parameters->find(name.key) : nullptr;
        effect.parameter(name.id) =
            read_parameter(entry, effect.parameter(name.id));
    }
    if (const json::Value* color = document.find("color"); color != nullptr) {
        effect.color = read_color(color);
    }
    effect.color_ramp = read_gradient(document.find("color_ramp"));
    effect.color_initial_ramp =
        read_gradient(document.find("color_initial_ramp"));
    effect.alpha_curve = read_curve(document.find("alpha_curve"));
    effect.turbulence = read_turbulence(document.find("turbulence"));
    effect.collision = read_collision(document.find("collision"));
    effect.gas = read_gas(document.find("gas"));
    effect.sub_emitter = read_sub_emitter(document.find("sub_emitter"));
    effect.draw = read_draw(document.find("draw"));
    effect.field = read_field(document.find("field"));
    effect.light = read_light(document.find("light"));
    return effect;
}

ParticleEffectAsset load_particle_effect(const std::filesystem::path& path) {
    ParticleEffectAsset effect =
        read_particle_effect_text(read_text_file(path));
    const std::optional<AssetMeta> meta = load_asset_meta(path);
    effect.id = meta.has_value() ? meta->id : Guid{};
    return effect;
}

Guid save_particle_effect(const ParticleEffectAsset& effect,
                          const std::filesystem::path& path,
                          const std::filesystem::path& backup_directory) {
    replace_text_file(path, write_particle_effect_text(effect),
                      backup_directory);
    if (effect.id.valid()) {
        save_asset_meta(path, AssetMeta{effect.id});
        return effect.id;
    }
    return ensure_asset_meta(path).id;
}

std::vector<std::string>
validate_particle_effect(const ParticleEffectAsset& effect) {
    std::vector<std::string> problems;
    if (effect.amount == 0) {
        problems.emplace_back("amount must be at least 1");
    }
    if (effect.amount > particle_effect_max_amount) {
        problems.push_back("amount exceeds " +
                           std::to_string(particle_effect_max_amount));
    }
    if (!(effect.lifetime > 0.0F)) {
        problems.emplace_back("lifetime must be positive");
    }
    if (effect.preprocess < 0.0F) {
        problems.emplace_back("preprocess must not be negative");
    }
    for (const auto& [name, value] :
         {std::pair{"explosiveness", effect.explosiveness},
          std::pair{"randomness", effect.randomness},
          std::pair{"lifetime_randomness", effect.lifetime_randomness},
          std::pair{"flatness", effect.flatness}}) {
        if (!fraction(value)) {
            problems.push_back(std::string{name} + " must lie in [0, 1]");
        }
    }
    const bool spread_valid =
        effect.spread_degrees >= 0.0F && effect.spread_degrees <= 180.0F;
    if (!spread_valid) {
        problems.emplace_back("spread_degrees must lie in [0, 180]");
    }
    if (length(effect.direction) <= 0.0F) {
        problems.emplace_back("direction must not be zero");
    }
    for (const ParameterName& name : parameter_names) {
        const ParticleParameter& parameter = effect.parameter(name.id);
        if (!(parameter.maximum >= parameter.minimum)) {
            problems.push_back(std::string{name.key} +
                               " has a maximum below its minimum");
        }
        check_curve(parameter.curve, name.key, problems);
    }
    check_curve(effect.alpha_curve, "alpha_curve", problems);
    check_gradient(effect.color_ramp, "color_ramp", problems);
    check_gradient(effect.color_initial_ramp, "color_initial_ramp", problems);
    const ParticleEmission& emission = effect.emission;
    if (emission.sphere_radius < 0.0F || emission.ring_radius < 0.0F ||
        emission.ring_inner_radius < 0.0F || emission.ring_height < 0.0F) {
        problems.emplace_back("emission sizes must not be negative");
    }
    if (emission.ring_inner_radius > emission.ring_radius) {
        problems.emplace_back("ring_inner_radius exceeds ring_radius");
    }
    if (emission.shape == ParticleEmissionShape::Ring &&
        length(emission.ring_axis) <= 0.0F) {
        problems.emplace_back("ring_axis must not be zero");
    }
    if (effect.turbulence.enabled && effect.turbulence.scale <= 0.0F) {
        problems.emplace_back("turbulence scale must be positive");
    }
    if (!fraction(effect.collision.friction)) {
        problems.emplace_back("collision friction must lie in [0, 1]");
    }
    if (!fraction(effect.collision.bounce)) {
        problems.emplace_back("collision bounce must lie in [0, 1]");
    }
    const ParticleSubEmitter& sub = effect.sub_emitter;
    if (sub.mode != ParticleSubEmitterMode::Disabled) {
        if (!sub.effect.asset.valid()) {
            problems.emplace_back("the sub emitter references no effect");
        } else if (effect.id.valid() && sub.effect.asset == effect.id) {
            problems.emplace_back("the sub emitter references this effect");
        }
        if (sub.amount == 0 || sub.amount > sub_emitter_max_amount) {
            problems.push_back("the sub emitter amount must lie in [1, " +
                               std::to_string(sub_emitter_max_amount) + "]");
        }
        if (sub.mode == ParticleSubEmitterMode::Constant &&
            sub.frequency <= 0.0F) {
            problems.emplace_back("the sub emitter frequency must be positive");
        }
        if (sub.mode == ParticleSubEmitterMode::AtCollision &&
            !effect.field.enabled &&
            effect.collision.mode == ParticleCollisionMode::Disabled) {
            problems.emplace_back(
                "the sub emitter fires on collision but collision is disabled");
        }
    }
    if (effect.draw.size <= 0.0F) {
        problems.emplace_back("draw size must be positive");
    }
    if (effect.draw.energy < 0.0F || effect.draw.emission < 0.0F ||
        effect.draw.density < 0.0F || effect.draw.soft_distance < 0.0F ||
        effect.draw.velocity_stretch < 0.0F) {
        problems.emplace_back("draw values must not be negative");
    }
    if (effect.draw.ambient_share < 0.0F || effect.draw.scatter_floor < 0.0F) {
        problems.emplace_back("draw lighting values must not be negative");
    }
    if (!inside(effect.draw.scatter_anisotropy, 0.0F, 0.99F)) {
        problems.emplace_back("scatter_anisotropy must lie in [0, 0.99]");
    }
    check_field(effect, problems);
    const ParticleGas& gas = effect.gas;
    if (gas.enabled) {
        if (!(gas.spacing > 0.0F) || !(gas.pressure >= 0.0F)) {
            problems.emplace_back(
                "gas needs a positive spacing and a non-negative pressure");
        }
        if (!fraction(gas.viscosity) || !fraction(gas.stir)) {
            problems.emplace_back("gas viscosity and stir must lie in [0, 1]");
        }
    }
    const ParticleLight& light = effect.light;
    if (light.enabled) {
        if (!(light.energy >= 0.0F) || !(light.range > 0.0F) ||
            !(light.size >= 0.0F)) {
            problems.emplace_back(
                "the light needs a positive range and non-negative energy "
                "and size");
        }
        if (!fraction(light.flicker)) {
            problems.emplace_back("light flicker must lie in [0, 1]");
        }
    }
    return problems;
}

} // namespace voxel
