#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"

#include <array>
#include <cstdint>
#include <stdexcept>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/document_file.hpp>

namespace voxel {
namespace {

constexpr const char* scene_format = "voxel.scene";
constexpr const char* prefab_format = "voxel.prefab";
constexpr const char* ui_format = "voxel.ui";

/**
 * @brief Serialises a component record.
 * @param component Component to write.
 * @return JSON object with id, type, schema version, enabled flag and ordered
 * properties.
 */
[[nodiscard]] json::Value write_component(const ComponentRecord& component) {
    json::Value properties = json::Value::array();
    for (const PropertyEntry& entry : component.properties) {
        json::Value property = write_property_value(entry.value);
        json::Value ordered = json::Value::object();
        ordered.set("key", json::Value::text(entry.key));
        ordered.set("type", *property.find("type"));
        ordered.set("value", *property.find("value"));
        properties.push(std::move(ordered));
    }
    json::Value result = json::Value::object();
    result.set("id", guid_text(component.id));
    result.set("type", json::Value::text(component.type));
    result.set("schema_version", json::Value::number(component.schema_version));
    result.set("enabled", json::Value::boolean(component.enabled));
    result.set("properties", std::move(properties));
    return result;
}

/**
 * @brief Parses a component record, defaulting missing fields.
 * @param source JSON object written by write_component.
 * @return The component record.
 */
[[nodiscard]] ComponentRecord read_component(const json::Value& source) {
    ComponentRecord result{};
    result.id = read_guid(source, "id");
    result.type = source.string_or("type", {});
    result.schema_version =
        static_cast<std::uint32_t>(source.number_or("schema_version", 1));
    result.enabled = source.bool_or("enabled", true);
    if (const json::Value* properties = source.find("properties");
        properties != nullptr && properties->is(json::Kind::Array)) {
        for (const json::Value& entry : properties->items()) {
            result.properties.push_back(PropertyEntry{
                entry.string_or("key", {}), read_property_value(entry)});
        }
    }
    return result;
}

/**
 * @brief Serialises an entity record with its transform, groups and components.
 * @param entity Entity to write.
 * @return JSON object for the entity.
 */
[[nodiscard]] json::Value write_entity(const EntityRecord& entity) {
    json::Value groups = json::Value::array();
    for (const std::string& group : entity.groups) {
        groups.push(json::Value::text(group));
    }
    json::Value components = json::Value::array();
    for (const ComponentRecord& component : entity.components) {
        components.push(write_component(component));
    }
    json::Value result = json::Value::object();
    result.set("id", guid_text(entity.id));
    result.set("name", json::Value::text(entity.name));
    result.set("parent", guid_text(entity.parent));
    result.set("order", json::Value::number(entity.order));
    result.set("active", json::Value::boolean(entity.active));
    result.set("transform", write_transform(entity.transform));
    result.set("groups", std::move(groups));
    result.set("components", std::move(components));
    return result;
}

/**
 * @brief Parses an entity record, defaulting missing fields.
 * @param source JSON object written by write_entity.
 * @return The entity record.
 */
[[nodiscard]] EntityRecord read_entity(const json::Value& source) {
    EntityRecord result{};
    result.id = read_guid(source, "id");
    result.name = source.string_or("name", {});
    result.parent = read_guid(source, "parent");
    result.order = static_cast<std::int32_t>(source.number_or("order", 0.0));
    result.active = source.bool_or("active", true);
    result.transform = read_transform(source.find("transform"));
    if (const json::Value* groups = source.find("groups");
        groups != nullptr && groups->is(json::Kind::Array)) {
        for (const json::Value& group : groups->items()) {
            result.groups.push_back(group.as_string());
        }
    }
    if (const json::Value* components = source.find("components");
        components != nullptr && components->is(json::Kind::Array)) {
        for (const json::Value& component : components->items()) {
            result.components.push_back(read_component(component));
        }
    }
    return result;
}

/**
 * @brief Serialises a prefab property override.
 * @param value Override to write.
 * @return JSON object naming the entity, component, property and typed value.
 */
[[nodiscard]] json::Value write_override(const PropertyOverride& value) {
    json::Value property = write_property_value(value.value);
    json::Value result = json::Value::object();
    result.set("entity", guid_text(value.entity));
    result.set("component", guid_text(value.component));
    result.set("property", json::Value::text(value.property));
    result.set("type", *property.find("type"));
    result.set("value", *property.find("value"));
    return result;
}

/**
 * @brief Parses a prefab property override.
 * @param source JSON object written by write_override.
 * @return The override.
 */
[[nodiscard]] PropertyOverride read_override(const json::Value& source) {
    PropertyOverride result{};
    result.entity = read_guid(source, "entity");
    result.component = read_guid(source, "component");
    result.property = source.string_or("property", {});
    result.value = read_property_value(source);
    return result;
}

/**
 * @brief Serialises a prefab instance with its overrides.
 * @param instance Instance to write.
 * @return JSON object for the instance.
 */
[[nodiscard]] json::Value write_instance(const PrefabInstanceRecord& instance) {
    json::Value overrides = json::Value::array();
    for (const PropertyOverride& value : instance.overrides) {
        overrides.push(write_override(value));
    }
    json::Value result = json::Value::object();
    result.set("id", guid_text(instance.id));
    result.set("name", json::Value::text(instance.name));
    result.set("parent", guid_text(instance.parent));
    result.set("order", json::Value::number(instance.order));
    result.set("active", json::Value::boolean(instance.active));
    result.set("transform", write_transform(instance.transform));
    result.set("prefab", write_asset_reference(instance.prefab));
    result.set("overrides", std::move(overrides));
    return result;
}

/**
 * @brief Parses a prefab instance record.
 * @param source JSON object written by write_instance.
 * @return The instance record.
 */
[[nodiscard]] PrefabInstanceRecord read_instance(const json::Value& source) {
    PrefabInstanceRecord result{};
    result.id = read_guid(source, "id");
    result.name = source.string_or("name", {});
    result.parent = read_guid(source, "parent");
    result.order = static_cast<std::int32_t>(source.number_or("order", 0.0));
    result.active = source.bool_or("active", true);
    result.transform = read_transform(source.find("transform"));
    result.prefab = read_asset_reference(source.find("prefab"));
    if (const json::Value* overrides = source.find("overrides");
        overrides != nullptr && overrides->is(json::Kind::Array)) {
        for (const json::Value& value : overrides->items()) {
            result.overrides.push_back(read_override(value));
        }
    }
    return result;
}

/**
 * @brief Serialises the entities and prefab instances of a document.
 * @param document Document to write.
 * @return JSON object holding the entities and instances arrays.
 */
[[nodiscard]] json::Value write_document(const EntityDocument& document) {
    json::Value entities = json::Value::array();
    for (const EntityRecord& entity : document.entities) {
        entities.push(write_entity(entity));
    }
    json::Value instances = json::Value::array();
    for (const PrefabInstanceRecord& instance : document.instances) {
        instances.push(write_instance(instance));
    }
    json::Value result = json::Value::object();
    result.set("entities", std::move(entities));
    result.set("instances", std::move(instances));
    return result;
}

/**
 * @brief Parses the entities and prefab instances of a document.
 * @param source JSON object holding the entities and instances arrays.
 * @return The document; missing arrays yield empty lists.
 */
[[nodiscard]] EntityDocument read_document(const json::Value& source) {
    EntityDocument result;
    if (const json::Value* entities = source.find("entities");
        entities != nullptr && entities->is(json::Kind::Array)) {
        for (const json::Value& entity : entities->items()) {
            result.entities.push_back(read_entity(entity));
        }
    }
    if (const json::Value* instances = source.find("instances");
        instances != nullptr && instances->is(json::Kind::Array)) {
        for (const json::Value& instance : instances->items()) {
            result.instances.push_back(read_instance(instance));
        }
    }
    return result;
}

/**
 * @brief Names a background mode for serialisation.
 * @param mode Background mode.
 * @return "sky" or "color".
 */
[[nodiscard]] const char* background_key(BackgroundMode mode) noexcept {
    return mode == BackgroundMode::Sky ? "sky" : "color";
}

/**
 * @brief Names an ambient source for serialisation.
 * @param source Ambient source.
 * @return "sky" or "color".
 */
[[nodiscard]] const char* ambient_key(AmbientSource source) noexcept {
    return source == AmbientSource::Sky ? "sky" : "color";
}

/**
 * @brief Names a tonemapper for serialisation.
 * @param value Tonemapper.
 * @return "aces" or "linear".
 */
[[nodiscard]] const char* tonemapper_key(Tonemapper value) noexcept {
    return value == Tonemapper::Aces ? "aces" : "linear";
}

/**
 * @brief Names a sky model for serialisation.
 * @param model Sky model.
 * @return "physical" or "gradient".
 */
[[nodiscard]] const char* sky_model_key(SkyModel model) noexcept {
    return model == SkyModel::Physical ? "physical" : "gradient";
}

/**
 * @brief Names an exposure mode for serialisation.
 * @param mode Exposure mode.
 * @return "auto" or "manual".
 */
[[nodiscard]] const char* exposure_mode_key(ExposureMode mode) noexcept {
    return mode == ExposureMode::Auto ? "auto" : "manual";
}

/**
 * @brief Serialises auto exposure settings.
 * @param settings Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_auto_exposure(const AutoExposure& settings) {
    json::Value result = json::Value::object();
    result.set("minimum", json::Value::number(settings.minimum));
    result.set("maximum", json::Value::number(settings.maximum));
    result.set("speed", json::Value::number(settings.speed));
    result.set("key", json::Value::number(settings.key));
    return result;
}

/**
 * @brief Parses auto exposure settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields left at their defaults.
 */
[[nodiscard]] AutoExposure read_auto_exposure(const json::Value* source) {
    AutoExposure settings{};
    if (source == nullptr) {
        return settings;
    }
    settings.minimum =
        static_cast<float>(source->number_or("minimum", settings.minimum));
    settings.maximum =
        static_cast<float>(source->number_or("maximum", settings.maximum));
    settings.speed =
        static_cast<float>(source->number_or("speed", settings.speed));
    settings.key = static_cast<float>(source->number_or("key", settings.key));
    return settings;
}

/**
 * @brief Serialises fog settings.
 * @param fog Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_fog(const Fog& fog) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(fog.enabled));
    result.set("color", write_color(fog.color));
    result.set("density", json::Value::number(fog.density));
    result.set("height", json::Value::number(fog.height));
    result.set("falloff", json::Value::number(fog.falloff));
    result.set("anisotropy", json::Value::number(fog.anisotropy));
    result.set("distance", json::Value::number(fog.distance));
    result.set("ambient", json::Value::number(fog.ambient));
    return result;
}

/**
 * @brief Parses fog settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields left at their defaults.
 */
[[nodiscard]] Fog read_fog(const json::Value* source) {
    Fog fog{};
    if (source == nullptr) {
        return fog;
    }
    const auto number = [source](std::string_view key, float fallback) {
        return static_cast<float>(source->number_or(key, fallback));
    };
    fog.enabled = source->bool_or("enabled", false);
    if (const json::Value* color = source->find("color"); color != nullptr) {
        fog.color = read_color(color);
    }
    fog.density = number("density", fog.density);
    fog.height = number("height", fog.height);
    fog.falloff = number("falloff", fog.falloff);
    fog.anisotropy = number("anisotropy", fog.anisotropy);
    fog.distance = number("distance", fog.distance);
    fog.ambient = number("ambient", fog.ambient);
    return fog;
}

/**
 * @brief Serialises cloud settings.
 * @param clouds Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_clouds(const Clouds& clouds) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(clouds.enabled));
    result.set("coverage", json::Value::number(clouds.coverage));
    result.set("density", json::Value::number(clouds.density));
    result.set("type", json::Value::number(clouds.type));
    result.set("bottom", json::Value::number(clouds.bottom));
    result.set("thickness", json::Value::number(clouds.thickness));
    result.set("erosion", json::Value::number(clouds.erosion));
    result.set("wind", write_vec3(clouds.wind));
    result.set("shadow", json::Value::number(clouds.shadow));
    result.set("shape_scale", json::Value::number(clouds.shape_scale));
    result.set("detail_scale", json::Value::number(clouds.detail_scale));
    result.set("weather_scale", json::Value::number(clouds.weather_scale));
    result.set("extinction", json::Value::number(clouds.extinction));
    result.set("forward_scattering",
               json::Value::number(clouds.forward_scattering));
    result.set("back_scattering", json::Value::number(clouds.back_scattering));
    result.set("back_weight", json::Value::number(clouds.back_weight));
    result.set("sun_scale", json::Value::number(clouds.sun_scale));
    result.set("ambient_scale", json::Value::number(clouds.ambient_scale));
    result.set("ambient_dimming", json::Value::number(clouds.ambient_dimming));
    result.set("shadow_extent", json::Value::number(clouds.shadow_extent));
    return result;
}

/**
 * @brief Serialises atmosphere settings.
 * @param atmosphere Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_atmosphere(const Atmosphere& atmosphere) {
    json::Value result = json::Value::object();
    result.set("planet_radius", json::Value::number(atmosphere.planet_radius));
    result.set("height", json::Value::number(atmosphere.height));
    result.set("rayleigh", write_color(atmosphere.rayleigh));
    result.set("rayleigh_height",
               json::Value::number(atmosphere.rayleigh_height));
    result.set("mie_height", json::Value::number(atmosphere.mie_height));
    result.set("mie_anisotropy",
               json::Value::number(atmosphere.mie_anisotropy));
    result.set("ozone", json::Value::number(atmosphere.ozone));
    return result;
}

/**
 * @brief Parses atmosphere settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields left at their defaults.
 */
[[nodiscard]] Atmosphere read_atmosphere(const json::Value* source) {
    Atmosphere atmosphere{};
    if (source == nullptr) {
        return atmosphere;
    }
    const auto number = [source](std::string_view key, float fallback) {
        return static_cast<float>(source->number_or(key, fallback));
    };
    atmosphere.planet_radius =
        number("planet_radius", atmosphere.planet_radius);
    atmosphere.height = number("height", atmosphere.height);
    if (const json::Value* rayleigh = source->find("rayleigh");
        rayleigh != nullptr) {
        atmosphere.rayleigh = read_color(rayleigh);
    }
    atmosphere.rayleigh_height =
        number("rayleigh_height", atmosphere.rayleigh_height);
    atmosphere.mie_height = number("mie_height", atmosphere.mie_height);
    atmosphere.mie_anisotropy =
        number("mie_anisotropy", atmosphere.mie_anisotropy);
    atmosphere.ozone = number("ozone", atmosphere.ozone);
    return atmosphere;
}

/**
 * @brief Parses cloud settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields left at their defaults.
 */
[[nodiscard]] Clouds read_clouds(const json::Value* source) {
    Clouds clouds{};
    if (source == nullptr) {
        return clouds;
    }
    const auto number = [source](std::string_view key, float fallback) {
        return static_cast<float>(source->number_or(key, fallback));
    };
    clouds.enabled = source->bool_or("enabled", false);
    clouds.coverage = number("coverage", clouds.coverage);
    clouds.density = number("density", clouds.density);
    clouds.type = number("type", clouds.type);
    clouds.bottom = number("bottom", clouds.bottom);
    clouds.thickness = number("thickness", clouds.thickness);
    clouds.erosion = number("erosion", clouds.erosion);
    if (const json::Value* wind = source->find("wind"); wind != nullptr) {
        clouds.wind = read_vec3(wind);
    }
    clouds.shadow = number("shadow", clouds.shadow);
    clouds.shape_scale = number("shape_scale", clouds.shape_scale);
    clouds.detail_scale = number("detail_scale", clouds.detail_scale);
    clouds.weather_scale = number("weather_scale", clouds.weather_scale);
    clouds.extinction = number("extinction", clouds.extinction);
    clouds.forward_scattering =
        number("forward_scattering", clouds.forward_scattering);
    clouds.back_scattering = number("back_scattering", clouds.back_scattering);
    clouds.back_weight = number("back_weight", clouds.back_weight);
    clouds.sun_scale = number("sun_scale", clouds.sun_scale);
    clouds.ambient_scale = number("ambient_scale", clouds.ambient_scale);
    clouds.ambient_dimming = number("ambient_dimming", clouds.ambient_dimming);
    clouds.shadow_extent = number("shadow_extent", clouds.shadow_extent);
    return clouds;
}

/**
 * @brief Serialises environment settings including fog, clouds and atmosphere.
 * @param settings Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value
write_environment(const EnvironmentSettings& settings) {
    json::Value result = json::Value::object();
    result.set("background_mode",
               json::Value::text(background_key(settings.background_mode)));
    result.set("background", write_color(settings.background));
    result.set("sky_model",
               json::Value::text(sky_model_key(settings.sky_model)));
    result.set("sky_top", write_color(settings.sky_top));
    result.set("sky_horizon", write_color(settings.sky_horizon));
    result.set("sky_ground", write_color(settings.sky_ground));
    result.set("sky_energy", json::Value::number(settings.sky_energy));
    result.set("sky_haze", json::Value::number(settings.sky_haze));
    result.set("star_energy", json::Value::number(settings.star_energy));
    result.set("star_axis", write_vec3(settings.star_axis));
    result.set("star_rotation", json::Value::number(settings.star_rotation));
    result.set("ambient_source",
               json::Value::text(ambient_key(settings.ambient_source)));
    result.set("ambient", write_color(settings.ambient));
    result.set("ambient_energy", json::Value::number(settings.ambient_energy));
    result.set("ambient_occlusion",
               json::Value::boolean(settings.ambient_occlusion));
    result.set("ambient_occlusion_distance",
               json::Value::number(settings.ambient_occlusion_distance));
    result.set("ambient_occlusion_intensity",
               json::Value::number(settings.ambient_occlusion_intensity));
    result.set("soft_shadows_enabled",
               json::Value::boolean(settings.soft_shadows_enabled));
    result.set("shadow_softness",
               json::Value::number(settings.shadow_softness));
    result.set("taa_enabled", json::Value::boolean(settings.taa_enabled));
    result.set("taa_history_weight",
               json::Value::number(settings.taa_history_weight));
    result.set("bloom_enabled", json::Value::boolean(settings.bloom_enabled));
    result.set("bloom_threshold",
               json::Value::number(settings.bloom_threshold));
    result.set("bloom_intensity",
               json::Value::number(settings.bloom_intensity));
    result.set("exposure", json::Value::number(settings.exposure));
    result.set("exposure_mode",
               json::Value::text(exposure_mode_key(settings.exposure_mode)));
    result.set("auto_exposure", write_auto_exposure(settings.auto_exposure));
    result.set("tonemapper",
               json::Value::text(tonemapper_key(settings.tonemapper)));
    result.set("fog", write_fog(settings.fog));
    result.set("clouds", write_clouds(settings.clouds));
    result.set("atmosphere", write_atmosphere(settings.atmosphere));
    return result;
}

/**
 * @brief Parses environment settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields replaced by their documented
 * defaults.
 */
[[nodiscard]] EnvironmentSettings read_environment(const json::Value* source) {
    EnvironmentSettings settings{};
    if (source == nullptr) {
        return settings;
    }
    settings.background_mode =
        source->string_or("background_mode", "color") == "sky"
            ? BackgroundMode::Sky
            : BackgroundMode::Color;
    settings.background = read_color(source->find("background"));
    settings.sky_model =
        source->string_or("sky_model", "gradient") == "physical"
            ? SkyModel::Physical
            : SkyModel::Gradient;
    settings.sky_top = read_color(source->find("sky_top"));
    settings.sky_horizon = read_color(source->find("sky_horizon"));
    settings.sky_ground = read_color(source->find("sky_ground"));
    settings.sky_energy =
        static_cast<float>(source->number_or("sky_energy", 1.0));
    settings.sky_haze = static_cast<float>(source->number_or("sky_haze", 1.0));
    settings.star_energy =
        static_cast<float>(source->number_or("star_energy", 0.0));
    if (const json::Value* axis = source->find("star_axis"); axis != nullptr) {
        settings.star_axis = read_vec3(axis);
    }
    settings.star_rotation =
        static_cast<float>(source->number_or("star_rotation", 0.0));
    settings.ambient_source =
        source->string_or("ambient_source", "sky") == "color"
            ? AmbientSource::Color
            : AmbientSource::Sky;
    settings.ambient = read_color(source->find("ambient"));
    settings.ambient_energy =
        static_cast<float>(source->number_or("ambient_energy", 1.0));
    settings.ambient_occlusion = source->bool_or("ambient_occlusion", true);
    settings.ambient_occlusion_distance = static_cast<float>(
        source->number_or("ambient_occlusion_distance", 2.4));
    settings.ambient_occlusion_intensity = static_cast<float>(
        source->number_or("ambient_occlusion_intensity", 1.0));
    settings.soft_shadows_enabled =
        source->bool_or("soft_shadows_enabled", true);
    settings.shadow_softness =
        static_cast<float>(source->number_or("shadow_softness", 1.0));
    settings.taa_enabled = source->bool_or("taa_enabled", true);
    settings.taa_history_weight =
        static_cast<float>(source->number_or("taa_history_weight", 0.92));
    settings.bloom_enabled = source->bool_or("bloom_enabled", true);
    settings.bloom_threshold =
        static_cast<float>(source->number_or("bloom_threshold", 1.0));
    settings.bloom_intensity =
        static_cast<float>(source->number_or("bloom_intensity", 0.08));
    settings.exposure = static_cast<float>(source->number_or("exposure", 1.0));
    settings.exposure_mode =
        source->string_or("exposure_mode", "manual") == "auto"
            ? ExposureMode::Auto
            : ExposureMode::Manual;
    settings.auto_exposure = read_auto_exposure(source->find("auto_exposure"));
    settings.tonemapper = source->string_or("tonemapper", "aces") == "linear"
                              ? Tonemapper::Linear
                              : Tonemapper::Aces;
    settings.fog = read_fog(source->find("fog"));
    settings.clouds = read_clouds(source->find("clouds"));
    settings.atmosphere = read_atmosphere(source->find("atmosphere"));
    return settings;
}

/**
 * @brief Serialises scene acoustics.
 * @param settings Settings to write.
 * @return JSON object with reverb, damping and ambient gain.
 */
[[nodiscard]] json::Value write_acoustics(const AudioEnvironment& settings) {
    json::Value result = json::Value::object();
    result.set("reverb_send", json::Value::number(settings.reverb.send));
    result.set("reverb_decay",
               json::Value::number(settings.reverb.decay_seconds));
    result.set("reverb_damping", json::Value::number(settings.reverb.damping));
    result.set("high_frequency_damping",
               json::Value::number(settings.high_frequency_damping));
    result.set("ambient_gain", json::Value::number(settings.ambient_gain));
    return result;
}

/**
 * @brief Parses scene acoustics.
 * @param source JSON object, or null for defaults.
 * @return The audio environment.
 */
[[nodiscard]] AudioEnvironment read_acoustics(const json::Value* source) {
    AudioEnvironment settings{};
    if (source == nullptr) {
        return settings;
    }
    settings.reverb.send =
        static_cast<float>(source->number_or("reverb_send", 0.0));
    settings.reverb.decay_seconds =
        static_cast<float>(source->number_or("reverb_decay", 1.2));
    settings.reverb.damping =
        static_cast<float>(source->number_or("reverb_damping", 0.5));
    settings.high_frequency_damping =
        static_cast<float>(source->number_or("high_frequency_damping", 0.0));
    settings.ambient_gain =
        static_cast<float>(source->number_or("ambient_gain", 1.0));
    return settings;
}

/**
 * @brief Serialises destruction settings.
 * @param settings Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value
write_destruction(const DestructionSettings& settings) {
    json::Value result = json::Value::object();
    result.set("enabled", json::Value::boolean(settings.enabled));
    result.set("minimum_impact_speed",
               json::Value::number(settings.minimum_impact_speed));
    result.set("stress_falloff_radius",
               json::Value::number(settings.stress_falloff_radius));
    result.set("maximum_damage_radius",
               json::Value::number(settings.maximum_damage_radius));
    return result;
}

/**
 * @brief Parses destruction settings.
 * @param source JSON object, or null for defaults.
 * @return The settings.
 */
[[nodiscard]] DestructionSettings read_destruction(const json::Value* source) {
    DestructionSettings settings{};
    if (source == nullptr) {
        return settings;
    }
    settings.enabled = source->bool_or("enabled", true);
    settings.minimum_impact_speed =
        static_cast<float>(source->number_or("minimum_impact_speed", 2.0));
    settings.stress_falloff_radius =
        static_cast<float>(source->number_or("stress_falloff_radius", 0.15));
    settings.maximum_damage_radius =
        static_cast<float>(source->number_or("maximum_damage_radius", 0.4));
    return settings;
}

/**
 * @brief Serialises physics settings.
 * @param settings Settings to write.
 * @return JSON object.
 */
[[nodiscard]] json::Value write_physics(const PhysicsSettings& settings) {
    json::Value result = json::Value::object();
    result.set("gravity", write_vec3(settings.gravity));
    result.set("fixed_step_seconds",
               json::Value::number(settings.fixed_step_seconds));
    result.set("substeps", json::Value::number(settings.substeps));
    result.set("max_steps_per_frame",
               json::Value::number(settings.max_steps_per_frame));
    result.set("contact_hertz", json::Value::number(settings.contact_hertz));
    result.set("contact_damping_ratio",
               json::Value::number(settings.contact_damping_ratio));
    result.set("contact_push_out_speed",
               json::Value::number(settings.contact_push_out_speed));
    result.set("restitution_threshold",
               json::Value::number(settings.restitution_threshold));
    result.set("linear_slop", json::Value::number(settings.linear_slop));
    result.set("sleeping_enabled",
               json::Value::boolean(settings.sleeping_enabled));
    result.set("sleep_velocity_threshold",
               json::Value::number(settings.sleep_velocity_threshold));
    result.set("sleep_angular_velocity_threshold",
               json::Value::number(settings.sleep_angular_velocity_threshold));
    result.set("time_to_sleep", json::Value::number(settings.time_to_sleep));
    result.set("continuous_enabled",
               json::Value::boolean(settings.continuous_enabled));
    return result;
}

/**
 * @brief Parses physics settings.
 * @param source JSON object, or null for defaults.
 * @return The settings, with absent fields left at their defaults.
 */
[[nodiscard]] PhysicsSettings read_physics(const json::Value* source) {
    PhysicsSettings settings{};
    if (source == nullptr) {
        return settings;
    }
    if (const json::Value* gravity = source->find("gravity")) {
        settings.gravity = read_vec3(gravity);
    }
    const auto number = [&](const char* name, double fallback) {
        return static_cast<float>(source->number_or(name, fallback));
    };
    const auto count = [&](const char* name, std::uint32_t fallback) {
        return static_cast<std::uint32_t>(
            source->number_or(name, static_cast<double>(fallback)));
    };
    settings.fixed_step_seconds =
        number("fixed_step_seconds", settings.fixed_step_seconds);
    settings.substeps = count("substeps", settings.substeps);
    settings.max_steps_per_frame =
        count("max_steps_per_frame", settings.max_steps_per_frame);
    settings.contact_hertz = number("contact_hertz", settings.contact_hertz);
    settings.contact_damping_ratio =
        number("contact_damping_ratio", settings.contact_damping_ratio);
    settings.contact_push_out_speed =
        number("contact_push_out_speed", settings.contact_push_out_speed);
    settings.restitution_threshold =
        number("restitution_threshold", settings.restitution_threshold);
    settings.linear_slop = number("linear_slop", settings.linear_slop);
    settings.sleeping_enabled =
        source->bool_or("sleeping_enabled", settings.sleeping_enabled);
    settings.sleep_velocity_threshold =
        number("sleep_velocity_threshold", settings.sleep_velocity_threshold);
    settings.sleep_angular_velocity_threshold =
        number("sleep_angular_velocity_threshold",
               settings.sleep_angular_velocity_threshold);
    settings.time_to_sleep = number("time_to_sleep", settings.time_to_sleep);
    settings.continuous_enabled =
        source->bool_or("continuous_enabled", settings.continuous_enabled);
    return settings;
}

/**
 * @brief Checks that a document has the expected format name and version.
 * @param document Parsed document.
 * @param format Required format name.
 * @param version Required format version.
 * @throws std::runtime_error When the format or version differs.
 */
void expect_format(const json::Value& document, const char* format,
                   std::uint32_t version) {
    const std::string found = document.string_or("format", {});
    if (found != format) {
        throw std::runtime_error{"not a " + std::string{format} +
                                 " document (found \"" + found + "\")"};
    }
    const auto found_version =
        static_cast<std::uint32_t>(document.number_or("format_version", 0));
    if (found_version != version) {
        throw std::runtime_error{std::string{format} + " format version " +
                                 std::to_string(found_version) +
                                 " is not supported; version " +
                                 std::to_string(version) + " is required"};
    }
}

/**
 * @brief Writes a document file and its identity sidecar.
 * @param path Document path.
 * @param text Serialised document.
 * @param id Identity to save, or an invalid Guid to keep or create one.
 * @param backup_directory Directory receiving a backup of the replaced file.
 * @return The asset identity stored in the sidecar.
 */
[[nodiscard]] Guid persist(const std::filesystem::path& path,
                           const std::string& text, Guid id,
                           const std::filesystem::path& backup_directory) {
    replace_text_file(path, text, backup_directory);
    if (id.valid()) {
        save_asset_meta(path, AssetMeta{id});
        return id;
    }
    return ensure_asset_meta(path).id;
}

/**
 * @brief Reads the identity of an asset from its sidecar.
 * @param path Asset path.
 * @return The stored Guid, or an invalid Guid when there is no sidecar.
 */
[[nodiscard]] Guid identity_of(const std::filesystem::path& path) {
    const std::optional<AssetMeta> meta = load_asset_meta(path);
    return meta.has_value() ? meta->id : Guid{};
}

} // namespace

std::string write_scene_text(const SceneAsset& asset) {
    json::Value settings = json::Value::object();
    settings.set("environment", write_environment(asset.settings.environment));
    settings.set("acoustics", write_acoustics(asset.settings.acoustics));
    settings.set("physics", write_physics(asset.settings.physics));
    settings.set("destruction", write_destruction(asset.settings.destruction));
    settings.set("starting_camera", guid_text(asset.settings.starting_camera));

    json::Value document = json::Value::object();
    document.set("format", json::Value::text(scene_format));
    document.set("format_version", json::Value::number(scene_format_version));
    document.set("settings", std::move(settings));
    const json::Value content = write_document(asset.content);
    document.set("entities", *content.find("entities"));
    document.set("instances", *content.find("instances"));
    return json::write(document);
}

SceneAsset read_scene_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document, scene_format, scene_format_version);
    SceneAsset asset;
    const json::Value* settings = document.find("settings");
    if (settings != nullptr) {
        asset.settings.environment =
            read_environment(settings->find("environment"));
        asset.settings.acoustics = read_acoustics(settings->find("acoustics"));
        asset.settings.physics = read_physics(settings->find("physics"));
        asset.settings.destruction =
            read_destruction(settings->find("destruction"));
        asset.settings.starting_camera =
            read_guid(*settings, "starting_camera");
    }
    asset.content = read_document(document);
    return asset;
}

std::string write_prefab_text(const PrefabAsset& asset) {
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(prefab_format));
    document.set("format_version", json::Value::number(prefab_format_version));
    const json::Value content = write_document(asset.content);
    document.set("entities", *content.find("entities"));
    document.set("instances", *content.find("instances"));
    return json::write(document);
}

PrefabAsset read_prefab_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document, prefab_format, prefab_format_version);
    PrefabAsset asset;
    asset.content = read_document(document);
    return asset;
}

std::string write_ui_text(const UiAsset& asset) {
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(ui_format));
    document.set("format_version", json::Value::number(ui_format_version));
    const json::Value content = write_document(asset.content);
    document.set("entities", *content.find("entities"));
    document.set("instances", *content.find("instances"));
    return json::write(document);
}

UiAsset read_ui_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document, ui_format, ui_format_version);
    UiAsset asset;
    asset.content = read_document(document);
    return asset;
}

SceneAsset load_scene(const std::filesystem::path& path) {
    SceneAsset asset = read_scene_text(read_text_file(path));
    asset.id = identity_of(path);
    return asset;
}

PrefabAsset load_prefab(const std::filesystem::path& path) {
    PrefabAsset asset = read_prefab_text(read_text_file(path));
    asset.id = identity_of(path);
    return asset;
}

UiAsset load_ui(const std::filesystem::path& path) {
    UiAsset asset = read_ui_text(read_text_file(path));
    asset.id = identity_of(path);
    return asset;
}

Guid save_scene(const SceneAsset& asset, const std::filesystem::path& path,
                const std::filesystem::path& backup_directory) {
    return persist(path, write_scene_text(asset), asset.id, backup_directory);
}

Guid save_prefab(const PrefabAsset& asset, const std::filesystem::path& path,
                 const std::filesystem::path& backup_directory) {
    return persist(path, write_prefab_text(asset), asset.id, backup_directory);
}

Guid save_ui(const UiAsset& asset, const std::filesystem::path& path,
             const std::filesystem::path& backup_directory) {
    return persist(path, write_ui_text(asset), asset.id, backup_directory);
}

} // namespace voxel
