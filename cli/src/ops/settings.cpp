#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <memory>
#include <utility>
#include <vector>

namespace voxel::cli {
namespace {

/** @brief The kind of value a scene setting holds. */
enum class SettingType : std::uint8_t {
    Bool,
    Float,
    Count,
    Color,
    Vector,
    Enum,
    Guid,
    Path
};

/**
 * @brief A settable scene setting: its key, value kind and, for enumerations,
 * the accepted values.
 */
struct SettingSpec {
    std::string_view key;
    SettingType type{SettingType::Float};
    std::vector<std::string_view> options;
};

/** @brief Returns every settable scene setting. */
[[nodiscard]] const std::vector<SettingSpec>& setting_specs() {
    static const std::vector<SettingSpec> specs{
        {"environment.background_mode", SettingType::Enum, {"color", "sky"}},
        {"environment.background", SettingType::Color, {}},
        {"environment.sky_model", SettingType::Enum, {"gradient", "physical"}},
        {"environment.sky_top", SettingType::Color, {}},
        {"environment.sky_horizon", SettingType::Color, {}},
        {"environment.sky_ground", SettingType::Color, {}},
        {"environment.sky_energy", SettingType::Float, {}},
        {"environment.sky_haze", SettingType::Float, {}},
        {"environment.star_energy", SettingType::Float, {}},
        {"environment.star_axis", SettingType::Vector, {}},
        {"environment.star_rotation", SettingType::Float, {}},
        {"environment.ambient_source", SettingType::Enum, {"color", "sky"}},
        {"environment.ambient", SettingType::Color, {}},
        {"environment.ambient_energy", SettingType::Float, {}},
        {"environment.ambient_occlusion", SettingType::Bool, {}},
        {"environment.ambient_occlusion_distance", SettingType::Float, {}},
        {"environment.ambient_occlusion_intensity", SettingType::Float, {}},
        {"environment.soft_shadows_enabled", SettingType::Bool, {}},
        {"environment.shadow_softness", SettingType::Float, {}},
        {"environment.taa_enabled", SettingType::Bool, {}},
        {"environment.taa_history_weight", SettingType::Float, {}},
        {"environment.bloom_enabled", SettingType::Bool, {}},
        {"environment.bloom_threshold", SettingType::Float, {}},
        {"environment.bloom_intensity", SettingType::Float, {}},
        {"environment.exposure", SettingType::Float, {}},
        {"environment.exposure_mode", SettingType::Enum, {"manual", "auto"}},
        {"environment.auto_exposure_minimum", SettingType::Float, {}},
        {"environment.auto_exposure_maximum", SettingType::Float, {}},
        {"environment.auto_exposure_speed", SettingType::Float, {}},
        {"environment.tonemapper", SettingType::Enum, {"linear", "aces"}},
        {"environment.fog_enabled", SettingType::Bool, {}},
        {"environment.fog_color", SettingType::Color, {}},
        {"environment.fog_density", SettingType::Float, {}},
        {"environment.fog_height", SettingType::Float, {}},
        {"environment.fog_falloff", SettingType::Float, {}},
        {"environment.fog_anisotropy", SettingType::Float, {}},
        {"environment.fog_distance", SettingType::Float, {}},
        {"environment.fog_ambient", SettingType::Float, {}},
        {"environment.clouds_enabled", SettingType::Bool, {}},
        {"environment.clouds_coverage", SettingType::Float, {}},
        {"environment.clouds_density", SettingType::Float, {}},
        {"environment.clouds_type", SettingType::Float, {}},
        {"environment.clouds_bottom", SettingType::Float, {}},
        {"environment.clouds_thickness", SettingType::Float, {}},
        {"environment.clouds_erosion", SettingType::Float, {}},
        {"environment.clouds_wind", SettingType::Vector, {}},
        {"environment.clouds_shadow", SettingType::Float, {}},
        {"environment.atmosphere_planet_radius", SettingType::Float, {}},
        {"environment.atmosphere_height", SettingType::Float, {}},
        {"environment.atmosphere_rayleigh_height", SettingType::Float, {}},
        {"environment.atmosphere_mie_height", SettingType::Float, {}},
        {"environment.atmosphere_mie_anisotropy", SettingType::Float, {}},
        {"environment.atmosphere_ozone", SettingType::Float, {}},
        {"environment.clouds_shape_scale", SettingType::Float, {}},
        {"environment.clouds_detail_scale", SettingType::Float, {}},
        {"environment.clouds_weather_scale", SettingType::Float, {}},
        {"environment.clouds_extinction", SettingType::Float, {}},
        {"environment.clouds_forward_scattering", SettingType::Float, {}},
        {"environment.clouds_back_scattering", SettingType::Float, {}},
        {"environment.clouds_back_weight", SettingType::Float, {}},
        {"environment.clouds_sun_scale", SettingType::Float, {}},
        {"environment.clouds_ambient_scale", SettingType::Float, {}},
        {"environment.clouds_ambient_dimming", SettingType::Float, {}},
        {"environment.clouds_shadow_extent", SettingType::Float, {}},
        {"environment.auto_exposure_key", SettingType::Float, {}},
        {"environment.atmosphere_rayleigh", SettingType::Color, {}},
        {"acoustics.reverb_send", SettingType::Float, {}},
        {"acoustics.reverb_decay", SettingType::Float, {}},
        {"acoustics.reverb_damping", SettingType::Float, {}},
        {"acoustics.high_frequency_damping", SettingType::Float, {}},
        {"acoustics.ambient_gain", SettingType::Float, {}},
        {"physics.gravity", SettingType::Vector, {}},
        {"physics.fixed_step_seconds", SettingType::Float, {}},
        {"physics.substeps", SettingType::Count, {}},
        {"physics.max_steps_per_frame", SettingType::Count, {}},
        {"physics.continuous_enabled", SettingType::Bool, {}},
        {"physics.contact_hertz", SettingType::Float, {}},
        {"physics.contact_damping_ratio", SettingType::Float, {}},
        {"physics.contact_push_out_speed", SettingType::Float, {}},
        {"physics.restitution_threshold", SettingType::Float, {}},
        {"physics.linear_slop", SettingType::Float, {}},
        {"physics.sleeping_enabled", SettingType::Bool, {}},
        {"physics.sleep_velocity_threshold", SettingType::Float, {}},
        {"physics.sleep_angular_velocity_threshold", SettingType::Float, {}},
        {"physics.time_to_sleep", SettingType::Float, {}},
        {"destruction.enabled", SettingType::Bool, {}},
        {"destruction.minimum_impact_speed", SettingType::Float, {}},
        {"destruction.stress_falloff_radius", SettingType::Float, {}},
        {"destruction.maximum_damage_radius", SettingType::Float, {}},
        {"starting_camera", SettingType::Guid, {}},
    };
    return specs;
}

/**
 * @brief Finds a setting by key.
 * @param key The dotted key, such as physics.gravity.
 * @return The setting, or null when the key is unknown.
 */
[[nodiscard]] const SettingSpec* find_setting(std::string_view key) {
    for (const SettingSpec& spec : setting_specs()) {
        if (spec.key == key) {
            return &spec;
        }
    }
    return nullptr;
}

/**
 * @brief Returns the float field of the scene settings that a key names.
 * @param settings The scene settings.
 * @param key The setting key.
 * @return The field, or null when the key is not a float setting.
 */
[[nodiscard]] float* float_of(SceneSettings& settings, std::string_view key) {
    EnvironmentSettings& environment = settings.environment;
    if (key == "environment.sky_energy") {
        return &environment.sky_energy;
    }
    if (key == "environment.sky_haze") {
        return &environment.sky_haze;
    }
    if (key == "environment.star_energy") {
        return &environment.star_energy;
    }
    if (key == "environment.star_rotation") {
        return &environment.star_rotation;
    }
    if (key == "environment.auto_exposure_minimum") {
        return &environment.auto_exposure.minimum;
    }
    if (key == "environment.auto_exposure_maximum") {
        return &environment.auto_exposure.maximum;
    }
    if (key == "environment.auto_exposure_speed") {
        return &environment.auto_exposure.speed;
    }
    if (key == "environment.ambient_energy") {
        return &environment.ambient_energy;
    }
    if (key == "environment.ambient_occlusion_distance") {
        return &environment.ambient_occlusion_distance;
    }
    if (key == "environment.ambient_occlusion_intensity") {
        return &environment.ambient_occlusion_intensity;
    }
    if (key == "environment.shadow_softness") {
        return &environment.shadow_softness;
    }
    if (key == "environment.taa_history_weight") {
        return &environment.taa_history_weight;
    }
    if (key == "environment.bloom_threshold") {
        return &environment.bloom_threshold;
    }
    if (key == "environment.bloom_intensity") {
        return &environment.bloom_intensity;
    }
    if (key == "environment.exposure") {
        return &environment.exposure;
    }
    if (key == "environment.fog_density") {
        return &environment.fog.density;
    }
    if (key == "environment.fog_height") {
        return &environment.fog.height;
    }
    if (key == "environment.fog_falloff") {
        return &environment.fog.falloff;
    }
    if (key == "environment.fog_anisotropy") {
        return &environment.fog.anisotropy;
    }
    if (key == "environment.fog_distance") {
        return &environment.fog.distance;
    }
    if (key == "environment.fog_ambient") {
        return &environment.fog.ambient;
    }
    if (key == "environment.clouds_coverage") {
        return &environment.clouds.coverage;
    }
    if (key == "environment.clouds_density") {
        return &environment.clouds.density;
    }
    if (key == "environment.clouds_type") {
        return &environment.clouds.type;
    }
    if (key == "environment.clouds_bottom") {
        return &environment.clouds.bottom;
    }
    if (key == "environment.clouds_thickness") {
        return &environment.clouds.thickness;
    }
    if (key == "environment.clouds_erosion") {
        return &environment.clouds.erosion;
    }
    if (key == "environment.clouds_shadow") {
        return &environment.clouds.shadow;
    }
    if (key == "environment.atmosphere_planet_radius") {
        return &environment.atmosphere.planet_radius;
    }
    if (key == "environment.atmosphere_height") {
        return &environment.atmosphere.height;
    }
    if (key == "environment.atmosphere_rayleigh_height") {
        return &environment.atmosphere.rayleigh_height;
    }
    if (key == "environment.atmosphere_mie_height") {
        return &environment.atmosphere.mie_height;
    }
    if (key == "environment.atmosphere_mie_anisotropy") {
        return &environment.atmosphere.mie_anisotropy;
    }
    if (key == "environment.atmosphere_ozone") {
        return &environment.atmosphere.ozone;
    }
    if (key == "environment.clouds_shape_scale") {
        return &environment.clouds.shape_scale;
    }
    if (key == "environment.clouds_detail_scale") {
        return &environment.clouds.detail_scale;
    }
    if (key == "environment.clouds_weather_scale") {
        return &environment.clouds.weather_scale;
    }
    if (key == "environment.clouds_extinction") {
        return &environment.clouds.extinction;
    }
    if (key == "environment.clouds_forward_scattering") {
        return &environment.clouds.forward_scattering;
    }
    if (key == "environment.clouds_back_scattering") {
        return &environment.clouds.back_scattering;
    }
    if (key == "environment.clouds_back_weight") {
        return &environment.clouds.back_weight;
    }
    if (key == "environment.clouds_sun_scale") {
        return &environment.clouds.sun_scale;
    }
    if (key == "environment.clouds_ambient_scale") {
        return &environment.clouds.ambient_scale;
    }
    if (key == "environment.clouds_ambient_dimming") {
        return &environment.clouds.ambient_dimming;
    }
    if (key == "environment.clouds_shadow_extent") {
        return &environment.clouds.shadow_extent;
    }
    if (key == "environment.auto_exposure_key") {
        return &environment.auto_exposure.key;
    }
    if (key == "acoustics.reverb_send") {
        return &settings.acoustics.reverb.send;
    }
    if (key == "acoustics.reverb_decay") {
        return &settings.acoustics.reverb.decay_seconds;
    }
    if (key == "acoustics.reverb_damping") {
        return &settings.acoustics.reverb.damping;
    }
    if (key == "acoustics.high_frequency_damping") {
        return &settings.acoustics.high_frequency_damping;
    }
    if (key == "acoustics.ambient_gain") {
        return &settings.acoustics.ambient_gain;
    }
    if (key == "physics.fixed_step_seconds") {
        return &settings.physics.fixed_step_seconds;
    }
    if (key == "physics.contact_hertz") {
        return &settings.physics.contact_hertz;
    }
    if (key == "physics.contact_damping_ratio") {
        return &settings.physics.contact_damping_ratio;
    }
    if (key == "physics.contact_push_out_speed") {
        return &settings.physics.contact_push_out_speed;
    }
    if (key == "physics.restitution_threshold") {
        return &settings.physics.restitution_threshold;
    }
    if (key == "physics.linear_slop") {
        return &settings.physics.linear_slop;
    }
    if (key == "physics.sleep_velocity_threshold") {
        return &settings.physics.sleep_velocity_threshold;
    }
    if (key == "physics.sleep_angular_velocity_threshold") {
        return &settings.physics.sleep_angular_velocity_threshold;
    }
    if (key == "physics.time_to_sleep") {
        return &settings.physics.time_to_sleep;
    }
    if (key == "destruction.minimum_impact_speed") {
        return &settings.destruction.minimum_impact_speed;
    }
    if (key == "destruction.stress_falloff_radius") {
        return &settings.destruction.stress_falloff_radius;
    }
    if (key == "destruction.maximum_damage_radius") {
        return &settings.destruction.maximum_damage_radius;
    }
    return nullptr;
}

/**
 * @brief Returns the boolean field of the scene settings that a key names.
 * @param settings The scene settings.
 * @param key The setting key.
 * @return The field, or null when the key is not a boolean setting.
 */
[[nodiscard]] bool* bool_of(SceneSettings& settings, std::string_view key) {
    if (key == "environment.ambient_occlusion") {
        return &settings.environment.ambient_occlusion;
    }
    if (key == "environment.soft_shadows_enabled") {
        return &settings.environment.soft_shadows_enabled;
    }
    if (key == "environment.taa_enabled") {
        return &settings.environment.taa_enabled;
    }
    if (key == "environment.bloom_enabled") {
        return &settings.environment.bloom_enabled;
    }
    if (key == "environment.fog_enabled") {
        return &settings.environment.fog.enabled;
    }
    if (key == "environment.clouds_enabled") {
        return &settings.environment.clouds.enabled;
    }
    if (key == "physics.continuous_enabled") {
        return &settings.physics.continuous_enabled;
    }
    if (key == "physics.sleeping_enabled") {
        return &settings.physics.sleeping_enabled;
    }
    if (key == "destruction.enabled") {
        return &settings.destruction.enabled;
    }
    return nullptr;
}

/**
 * @brief Returns the count field of the scene settings that a key names.
 * @param settings The scene settings.
 * @param key The setting key.
 * @return The field, or null when the key is not a count setting.
 */
[[nodiscard]] std::uint32_t* count_of(SceneSettings& settings,
                                      std::string_view key) {
    if (key == "physics.substeps") {
        return &settings.physics.substeps;
    }
    if (key == "physics.max_steps_per_frame") {
        return &settings.physics.max_steps_per_frame;
    }
    return nullptr;
}

/**
 * @brief Returns the color field of the scene settings that a key names.
 * @param settings The scene settings.
 * @param key The setting key.
 * @return The field, or null when the key is not a color setting.
 */
[[nodiscard]] Color* color_of(SceneSettings& settings, std::string_view key) {
    EnvironmentSettings& environment = settings.environment;
    if (key == "environment.background") {
        return &environment.background;
    }
    if (key == "environment.sky_top") {
        return &environment.sky_top;
    }
    if (key == "environment.sky_horizon") {
        return &environment.sky_horizon;
    }
    if (key == "environment.sky_ground") {
        return &environment.sky_ground;
    }
    if (key == "environment.ambient") {
        return &environment.ambient;
    }
    if (key == "environment.fog_color") {
        return &environment.fog.color;
    }
    if (key == "environment.atmosphere_rayleigh") {
        return &environment.atmosphere.rayleigh;
    }
    return nullptr;
}

/**
 * @brief Returns the vector field of the scene settings that a key names.
 * @param settings The scene settings.
 * @param key The setting key.
 * @return The field, or null when the key is not a vector setting.
 */
[[nodiscard]] Vec3* vector_of(SceneSettings& settings, std::string_view key) {
    if (key == "environment.star_axis") {
        return &settings.environment.star_axis;
    }
    if (key == "environment.clouds_wind") {
        return &settings.environment.clouds.wind;
    }
    if (key == "physics.gravity") {
        return &settings.physics.gravity;
    }
    return nullptr;
}

/**
 * @brief Returns the current value of an enumeration setting as its key.
 * @param settings The scene settings.
 * @param key The setting key.
 */
[[nodiscard]] std::string enum_text(const SceneSettings& settings,
                                    std::string_view key) {
    const EnvironmentSettings& environment = settings.environment;
    if (key == "environment.background_mode") {
        return environment.background_mode == BackgroundMode::Sky ? "sky"
                                                                  : "color";
    }
    if (key == "environment.ambient_source") {
        return environment.ambient_source == AmbientSource::Sky ? "sky"
                                                                : "color";
    }
    if (key == "environment.sky_model") {
        return environment.sky_model == SkyModel::Physical ? "physical"
                                                           : "gradient";
    }
    if (key == "environment.exposure_mode") {
        return environment.exposure_mode == ExposureMode::Auto ? "auto"
                                                               : "manual";
    }
    return environment.tonemapper == Tonemapper::Aces ? "aces" : "linear";
}

/**
 * @brief Sets an enumeration setting from its key.
 * @param settings The scene settings.
 * @param spec The setting.
 * @param value The new value's key.
 */
void set_enum(SceneSettings& settings, const SettingSpec& spec,
              std::string_view value) {
    const std::string_view key = spec.key;
    EnvironmentSettings& environment = settings.environment;
    if (key == "environment.background_mode") {
        environment.background_mode =
            value == "sky" ? BackgroundMode::Sky : BackgroundMode::Color;
        return;
    }
    if (key == "environment.ambient_source") {
        environment.ambient_source =
            value == "sky" ? AmbientSource::Sky : AmbientSource::Color;
        return;
    }
    if (key == "environment.sky_model") {
        environment.sky_model =
            value == "physical" ? SkyModel::Physical : SkyModel::Gradient;
        return;
    }
    if (key == "environment.exposure_mode") {
        environment.exposure_mode =
            value == "auto" ? ExposureMode::Auto : ExposureMode::Manual;
        return;
    }
    environment.tonemapper =
        value == "aces" ? Tonemapper::Aces : Tonemapper::Linear;
}

/** @brief Describes every scene setting as an object keyed by setting key. */
[[nodiscard]] Value read_settings(const SceneSettings& settings) {
    Value out = Value::object();
    SceneSettings copy = settings;
    for (const SettingSpec& spec : setting_specs()) {
        const std::string key{spec.key};
        switch (spec.type) {
        case SettingType::Bool:
            out.set(key, Value::boolean(*bool_of(copy, spec.key)));
            break;
        case SettingType::Float:
            out.set(key, Value::number(
                             static_cast<double>(*float_of(copy, spec.key))));
            break;
        case SettingType::Count:
            out.set(key, Value::number(
                             static_cast<double>(*count_of(copy, spec.key))));
            break;
        case SettingType::Color:
            out.set(key, from_color(*color_of(copy, spec.key)));
            break;
        case SettingType::Vector:
            out.set(key, from_vec3(*vector_of(copy, spec.key)));
            break;
        case SettingType::Enum:
            out.set(key, Value::text(enum_text(settings, spec.key)));
            break;
        case SettingType::Guid:
            out.set(key, Value::text(to_string(settings.starting_camera)));
            break;
        }
    }
    return out;
}

} // namespace

OpResult scene_settings(Context& context, const Invocation& call) {
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    if (open->document.kind() != authoring::DocumentKind::Scene) {
        return failed(ExitCode::Usage, "not_a_scene",
                      "Only a scene carries settings", open->located.relative,
                      {});
    }
    if (call.count() < 2) {
        Value current = read_settings(open->document.settings());
        current.set("address", open->located.relative);
        return fields(std::move(current));
    }
    SceneSettings after = open->document.settings();
    for (std::size_t index = 1; index < call.count(); ++index) {
        const std::string_view text = call.argument(index);
        const std::size_t equals = text.find('=');
        if (equals == std::string_view::npos) {
            return failed(ExitCode::Usage, "bad_assignment",
                          "Write settings as <key>=<value>",
                          open->located.relative, std::string{text});
        }
        const std::string_view key = text.substr(0, equals);
        const std::string_view value = text.substr(equals + 1);
        const SettingSpec* spec = find_setting(key);
        if (spec == nullptr) {
            return failed(ExitCode::Validation, "unknown_setting",
                          "No scene setting is named " + std::string{key},
                          open->located.relative, std::string{key});
        }
        switch (spec->type) {
        case SettingType::Bool:
            *bool_of(after, key) = value == "true" || value == "1";
            break;
        case SettingType::Float: {
            Vec3 parsed{};
            if (!read_vector(std::string{value} + ",0,0", parsed)) {
                return failed(ExitCode::Validation, "bad_number",
                              std::string{key} + " takes a number",
                              open->located.relative, std::string{key});
            }
            *float_of(after, key) = parsed.x;
            break;
        }
        case SettingType::Count: {
            Vec3 parsed{};
            if (!read_vector(std::string{value} + ",0,0", parsed) ||
                parsed.x < 0.0F) {
                return failed(ExitCode::Validation, "bad_count",
                              std::string{key} +
                                  " takes a whole number of at least zero",
                              open->located.relative, std::string{key});
            }
            *count_of(after, key) = static_cast<std::uint32_t>(parsed.x);
            break;
        }
        case SettingType::Color: {
            Vec3 parsed{};
            if (!read_vector(value, parsed)) {
                return failed(ExitCode::Validation, "bad_color",
                              std::string{key} + " takes r,g,b",
                              open->located.relative, std::string{key});
            }
            *color_of(after, key) = Color{parsed.x, parsed.y, parsed.z};
            break;
        }
        case SettingType::Vector: {
            Vec3 parsed{};
            if (!read_vector(value, parsed)) {
                return failed(ExitCode::Validation, "bad_vector",
                              std::string{key} + " takes x,y,z",
                              open->located.relative, std::string{key});
            }
            *vector_of(after, key) = parsed;
            break;
        }
        case SettingType::Enum: {
            const bool known =
                std::ranges::find(spec->options, value) != spec->options.end();
            if (!known) {
                return failed(ExitCode::Validation, "bad_option",
                              std::string{key} + " takes one of " +
                                  std::string{spec->options.front()} + ", " +
                                  std::string{spec->options.back()},
                              open->located.relative, std::string{key});
            }
            set_enum(after, *spec, value);
            break;
        }
        case SettingType::Guid: {
            if (value.empty() || value == "none") {
                after.starting_camera = Guid{};
                break;
            }
            const std::optional<Guid> camera = guid_from_string(value);
            if (!camera.has_value()) {
                return failed(ExitCode::Validation, "bad_guid",
                              std::string{key} + " takes an entity Guid",
                              open->located.relative, std::string{key});
            }
            after.starting_camera = *camera;
            break;
        }
        }
    }
    Value out = read_settings(after);
    out.set("address", open->located.relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Scene Settings");
    }
    if (after == open->document.settings()) {
        return fields(std::move(out));
    }
    open->document.apply(std::make_unique<authoring::SetSettingsCommand>(
        after, "Scene Settings"));
    return saved(context, *open, std::move(out), "Scene Settings");
}

} // namespace voxel::cli
