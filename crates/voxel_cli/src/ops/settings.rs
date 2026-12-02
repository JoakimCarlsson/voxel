//! The `scene settings` command: reading and writing a scene's environment,
//! acoustics, physics, destruction and starting camera.

use voxel_authoring::document::{Command, DocumentKind};
use voxel_document::{
    AmbientSource, BackgroundMode, Color, ExposureMode, Guid, SceneSettings, SkyModel, Tonemapper,
};
use voxel_math::Vec3;

use super::describe::{from_color, from_vec3, read_vector};
use super::targets::read_address;
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, dry_run, many, required, saved,
};
use crate::output::{ExitCode, Failure, OpResult, Value, failed_at, fields};

/// The name the edit is filed under in the history.
const COMMAND_NAME: &str = "Scene Settings";

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "scene",
            "settings",
            "Read and write environment, physics, destruction and camera",
            scene_settings,
        )
        .mutating()
        .with_arguments(vec![
            required("document", ArgumentType::Address, "A scene"),
            many("assignment", ArgumentType::Assignment, "<key>=<value>"),
        ]),
    ]
}

/// The kind of value a scene setting holds, with the way to reach it.
enum Setting {
    /// A boolean.
    Bool(fn(&mut SceneSettings) -> &mut bool),
    /// A float.
    Float(fn(&mut SceneSettings) -> &mut f32),
    /// A whole number of at least zero.
    Count(fn(&mut SceneSettings) -> &mut u32),
    /// A colour.
    Color(fn(&mut SceneSettings) -> &mut Color),
    /// A vector.
    Vector(fn(&mut SceneSettings) -> &mut Vec3),
    /// One of a few keys.
    Choice {
        /// The accepted keys.
        options: &'static [&'static str],
        /// The key of the current value.
        read: fn(&SceneSettings) -> &'static str,
        /// Sets the value from a key.
        write: fn(&mut SceneSettings, &str),
    },
    /// The identity of the camera the game starts through.
    StartingCamera,
}

/// A settable scene setting: its key and what it holds.
struct SettingSpec {
    /// The dotted key.
    key: &'static str,
    /// The value kind.
    setting: Setting,
}

/// A boolean setting.
const fn boolean(key: &'static str, field: fn(&mut SceneSettings) -> &mut bool) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Bool(field),
    }
}

/// A float setting.
const fn float(key: &'static str, field: fn(&mut SceneSettings) -> &mut f32) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Float(field),
    }
}

/// A count setting.
const fn count(key: &'static str, field: fn(&mut SceneSettings) -> &mut u32) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Count(field),
    }
}

/// A colour setting.
const fn color(key: &'static str, field: fn(&mut SceneSettings) -> &mut Color) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Color(field),
    }
}

/// A vector setting.
const fn vector(key: &'static str, field: fn(&mut SceneSettings) -> &mut Vec3) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Vector(field),
    }
}

/// An enumeration setting.
const fn choice(
    key: &'static str,
    options: &'static [&'static str],
    read: fn(&SceneSettings) -> &'static str,
    write: fn(&mut SceneSettings, &str),
) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::Choice {
            options,
            read,
            write,
        },
    }
}

/// The starting camera setting.
const fn starting_camera(key: &'static str) -> SettingSpec {
    SettingSpec {
        key,
        setting: Setting::StartingCamera,
    }
}

/// Every settable scene setting in the order they are reported.
const SETTINGS: &[SettingSpec] = &[
    choice(
        "environment.background_mode",
        &["color", "sky"],
        |s| match s.environment.background_mode {
            BackgroundMode::Sky => "sky",
            BackgroundMode::Color => "color",
        },
        |s, value| {
            s.environment.background_mode = if value == "sky" {
                BackgroundMode::Sky
            } else {
                BackgroundMode::Color
            };
        },
    ),
    color("environment.background", |s| &mut s.environment.background),
    choice(
        "environment.sky_model",
        &["gradient", "physical"],
        |s| match s.environment.sky_model {
            SkyModel::Physical => "physical",
            SkyModel::Gradient => "gradient",
        },
        |s, value| {
            s.environment.sky_model = if value == "physical" {
                SkyModel::Physical
            } else {
                SkyModel::Gradient
            };
        },
    ),
    color("environment.sky_top", |s| &mut s.environment.sky_top),
    color("environment.sky_horizon", |s| {
        &mut s.environment.sky_horizon
    }),
    color("environment.sky_ground", |s| &mut s.environment.sky_ground),
    float("environment.sky_energy", |s| &mut s.environment.sky_energy),
    float("environment.sky_haze", |s| &mut s.environment.sky_haze),
    float("environment.star_energy", |s| {
        &mut s.environment.star_energy
    }),
    vector("environment.star_axis", |s| &mut s.environment.star_axis),
    float("environment.star_rotation", |s| {
        &mut s.environment.star_rotation
    }),
    choice(
        "environment.ambient_source",
        &["color", "sky"],
        |s| match s.environment.ambient_source {
            AmbientSource::Sky => "sky",
            AmbientSource::Color => "color",
        },
        |s, value| {
            s.environment.ambient_source = if value == "sky" {
                AmbientSource::Sky
            } else {
                AmbientSource::Color
            };
        },
    ),
    color("environment.ambient", |s| &mut s.environment.ambient),
    float("environment.ambient_energy", |s| {
        &mut s.environment.ambient_energy
    }),
    boolean("environment.ambient_occlusion", |s| {
        &mut s.environment.ambient_occlusion
    }),
    float("environment.ambient_occlusion_distance", |s| {
        &mut s.environment.ambient_occlusion_distance
    }),
    float("environment.ambient_occlusion_intensity", |s| {
        &mut s.environment.ambient_occlusion_intensity
    }),
    boolean("environment.soft_shadows_enabled", |s| {
        &mut s.environment.soft_shadows_enabled
    }),
    float("environment.shadow_softness", |s| {
        &mut s.environment.shadow_softness
    }),
    boolean("environment.taa_enabled", |s| {
        &mut s.environment.taa_enabled
    }),
    float("environment.taa_history_weight", |s| {
        &mut s.environment.taa_history_weight
    }),
    boolean("environment.bloom_enabled", |s| {
        &mut s.environment.bloom_enabled
    }),
    float("environment.bloom_threshold", |s| {
        &mut s.environment.bloom_threshold
    }),
    float("environment.bloom_intensity", |s| {
        &mut s.environment.bloom_intensity
    }),
    float("environment.exposure", |s| &mut s.environment.exposure),
    choice(
        "environment.exposure_mode",
        &["manual", "auto"],
        |s| match s.environment.exposure_mode {
            ExposureMode::Auto => "auto",
            ExposureMode::Manual => "manual",
        },
        |s, value| {
            s.environment.exposure_mode = if value == "auto" {
                ExposureMode::Auto
            } else {
                ExposureMode::Manual
            };
        },
    ),
    float("environment.auto_exposure_minimum", |s| {
        &mut s.environment.auto_exposure.minimum
    }),
    float("environment.auto_exposure_maximum", |s| {
        &mut s.environment.auto_exposure.maximum
    }),
    float("environment.auto_exposure_speed", |s| {
        &mut s.environment.auto_exposure.speed
    }),
    choice(
        "environment.tonemapper",
        &["linear", "aces", "exponential"],
        |s| match s.environment.tonemapper {
            Tonemapper::Aces => "aces",
            Tonemapper::Linear => "linear",
            Tonemapper::Exponential => "exponential",
        },
        |s, value| {
            s.environment.tonemapper = match value {
                "aces" => Tonemapper::Aces,
                "linear" => Tonemapper::Linear,
                _ => Tonemapper::Exponential,
            };
        },
    ),
    float("environment.saturation", |s| &mut s.environment.saturation),
    color("environment.color_balance", |s| {
        &mut s.environment.color_balance
    }),
    float("environment.gamma", |s| &mut s.environment.gamma),
    boolean("environment.depth_of_field_enabled", |s| {
        &mut s.environment.depth_of_field.enabled
    }),
    boolean("environment.depth_of_field_auto_focus", |s| {
        &mut s.environment.depth_of_field.auto_focus
    }),
    float("environment.depth_of_field_focus_distance", |s| {
        &mut s.environment.depth_of_field.focus_distance
    }),
    float("environment.depth_of_field_aperture", |s| {
        &mut s.environment.depth_of_field.aperture
    }),
    float("environment.depth_of_field_max_radius", |s| {
        &mut s.environment.depth_of_field.max_radius
    }),
    boolean("environment.motion_blur_enabled", |s| {
        &mut s.environment.motion_blur.enabled
    }),
    float("environment.motion_blur_shutter", |s| {
        &mut s.environment.motion_blur.shutter
    }),
    boolean("environment.fog_enabled", |s| {
        &mut s.environment.fog.enabled
    }),
    color("environment.fog_color", |s| &mut s.environment.fog.color),
    float("environment.fog_density", |s| {
        &mut s.environment.fog.density
    }),
    float("environment.fog_height", |s| &mut s.environment.fog.height),
    float("environment.fog_falloff", |s| {
        &mut s.environment.fog.falloff
    }),
    float("environment.fog_anisotropy", |s| {
        &mut s.environment.fog.anisotropy
    }),
    float("environment.fog_distance", |s| {
        &mut s.environment.fog.distance
    }),
    float("environment.fog_ambient", |s| {
        &mut s.environment.fog.ambient
    }),
    boolean("environment.clouds_enabled", |s| {
        &mut s.environment.clouds.enabled
    }),
    float("environment.clouds_coverage", |s| {
        &mut s.environment.clouds.coverage
    }),
    float("environment.clouds_density", |s| {
        &mut s.environment.clouds.density
    }),
    float("environment.clouds_type", |s| {
        &mut s.environment.clouds.kind
    }),
    float("environment.clouds_bottom", |s| {
        &mut s.environment.clouds.bottom
    }),
    float("environment.clouds_thickness", |s| {
        &mut s.environment.clouds.thickness
    }),
    float("environment.clouds_erosion", |s| {
        &mut s.environment.clouds.erosion
    }),
    vector("environment.clouds_wind", |s| {
        &mut s.environment.clouds.wind
    }),
    float("environment.clouds_shadow", |s| {
        &mut s.environment.clouds.shadow
    }),
    float("environment.atmosphere_planet_radius", |s| {
        &mut s.environment.atmosphere.planet_radius
    }),
    float("environment.atmosphere_height", |s| {
        &mut s.environment.atmosphere.height
    }),
    float("environment.atmosphere_rayleigh_height", |s| {
        &mut s.environment.atmosphere.rayleigh_height
    }),
    float("environment.atmosphere_mie_height", |s| {
        &mut s.environment.atmosphere.mie_height
    }),
    float("environment.atmosphere_mie_anisotropy", |s| {
        &mut s.environment.atmosphere.mie_anisotropy
    }),
    float("environment.atmosphere_ozone", |s| {
        &mut s.environment.atmosphere.ozone
    }),
    float("environment.clouds_shape_scale", |s| {
        &mut s.environment.clouds.shape_scale
    }),
    float("environment.clouds_detail_scale", |s| {
        &mut s.environment.clouds.detail_scale
    }),
    float("environment.clouds_weather_scale", |s| {
        &mut s.environment.clouds.weather_scale
    }),
    float("environment.clouds_extinction", |s| {
        &mut s.environment.clouds.extinction
    }),
    float("environment.clouds_forward_scattering", |s| {
        &mut s.environment.clouds.forward_scattering
    }),
    float("environment.clouds_back_scattering", |s| {
        &mut s.environment.clouds.back_scattering
    }),
    float("environment.clouds_back_weight", |s| {
        &mut s.environment.clouds.back_weight
    }),
    float("environment.clouds_sun_scale", |s| {
        &mut s.environment.clouds.sun_scale
    }),
    float("environment.clouds_ambient_scale", |s| {
        &mut s.environment.clouds.ambient_scale
    }),
    float("environment.clouds_ambient_dimming", |s| {
        &mut s.environment.clouds.ambient_dimming
    }),
    float("environment.clouds_shadow_extent", |s| {
        &mut s.environment.clouds.shadow_extent
    }),
    float("environment.auto_exposure_key", |s| {
        &mut s.environment.auto_exposure.key
    }),
    color("environment.atmosphere_rayleigh", |s| {
        &mut s.environment.atmosphere.rayleigh
    }),
    float("acoustics.reverb_send", |s| &mut s.acoustics.reverb_send),
    float("acoustics.reverb_decay", |s| &mut s.acoustics.reverb_decay),
    float("acoustics.reverb_damping", |s| {
        &mut s.acoustics.reverb_damping
    }),
    float("acoustics.high_frequency_damping", |s| {
        &mut s.acoustics.high_frequency_damping
    }),
    float("acoustics.ambient_gain", |s| &mut s.acoustics.ambient_gain),
    vector("physics.gravity", |s| &mut s.physics.gravity),
    float("physics.fixed_step_seconds", |s| {
        &mut s.physics.fixed_step_seconds
    }),
    count("physics.substeps", |s| &mut s.physics.substeps),
    count("physics.max_steps_per_frame", |s| {
        &mut s.physics.max_steps_per_frame
    }),
    boolean("physics.continuous_enabled", |s| {
        &mut s.physics.continuous_enabled
    }),
    float("physics.contact_hertz", |s| &mut s.physics.contact_hertz),
    float("physics.contact_damping_ratio", |s| {
        &mut s.physics.contact_damping_ratio
    }),
    float("physics.contact_push_out_speed", |s| {
        &mut s.physics.contact_push_out_speed
    }),
    float("physics.restitution_threshold", |s| {
        &mut s.physics.restitution_threshold
    }),
    float("physics.linear_slop", |s| &mut s.physics.linear_slop),
    boolean("physics.sleeping_enabled", |s| {
        &mut s.physics.sleeping_enabled
    }),
    float("physics.sleep_velocity_threshold", |s| {
        &mut s.physics.sleep_velocity_threshold
    }),
    float("physics.sleep_angular_velocity_threshold", |s| {
        &mut s.physics.sleep_angular_velocity_threshold
    }),
    float("physics.time_to_sleep", |s| &mut s.physics.time_to_sleep),
    boolean("destruction.enabled", |s| &mut s.destruction.enabled),
    float("destruction.minimum_impact_speed", |s| {
        &mut s.destruction.minimum_impact_speed
    }),
    float("destruction.stress_falloff_radius", |s| {
        &mut s.destruction.stress_falloff_radius
    }),
    float("destruction.maximum_damage_radius", |s| {
        &mut s.destruction.maximum_damage_radius
    }),
    starting_camera("starting_camera"),
];

/// Finds a setting by its dotted key.
fn find_setting(key: &str) -> Option<&'static SettingSpec> {
    SETTINGS.iter().find(|spec| spec.key == key)
}

/// Describes every scene setting as an object keyed by setting key.
fn read_settings(settings: &SceneSettings) -> Value {
    let mut out = Value::object();
    let mut copy = settings.clone();
    for spec in SETTINGS {
        let described = match &spec.setting {
            Setting::Bool(field) => Value::boolean(*field(&mut copy)),
            Setting::Float(field) => Value::number(f64::from(*field(&mut copy))),
            Setting::Count(field) => Value::number(f64::from(*field(&mut copy))),
            Setting::Color(field) => from_color(*field(&mut copy)),
            Setting::Vector(field) => from_vec3(*field(&mut copy)),
            Setting::Choice { read, .. } => Value::text(read(settings)),
            Setting::StartingCamera => Value::text(settings.starting_camera.to_text()),
        };
        out.set(spec.key, described);
    }
    out
}

/// Reads a single number the way a setting takes it.
fn read_number(value: &str) -> Option<f32> {
    read_vector(&format!("{value},0,0")).map(|parsed| parsed.x)
}

/// Why a setting's value could not be taken: the error key and message.
struct Rejection {
    /// The stable error key.
    error: &'static str,
    /// The message.
    message: String,
}

/// Sets one setting from the text after its equals sign.
fn assign(settings: &mut SceneSettings, spec: &SettingSpec, value: &str) -> Result<(), Rejection> {
    let key = spec.key;
    match &spec.setting {
        Setting::Bool(field) => *field(settings) = value == "true" || value == "1",
        Setting::Float(field) => {
            *field(settings) = read_number(value).ok_or_else(|| Rejection {
                error: "bad_number",
                message: format!("{key} takes a number"),
            })?;
        }
        Setting::Count(field) => {
            let parsed = read_number(value)
                .filter(|parsed| *parsed >= 0.0)
                .ok_or_else(|| Rejection {
                    error: "bad_count",
                    message: format!("{key} takes a whole number of at least zero"),
                })?;
            *field(settings) = parsed as u32;
        }
        Setting::Color(field) => {
            let parsed = read_vector(value).ok_or_else(|| Rejection {
                error: "bad_color",
                message: format!("{key} takes r,g,b"),
            })?;
            *field(settings) = Color::new(parsed.x, parsed.y, parsed.z);
        }
        Setting::Vector(field) => {
            *field(settings) = read_vector(value).ok_or_else(|| Rejection {
                error: "bad_vector",
                message: format!("{key} takes x,y,z"),
            })?;
        }
        Setting::Choice { options, write, .. } => {
            if !options.contains(&value) {
                return Err(Rejection {
                    error: "bad_option",
                    message: format!(
                        "{key} takes one of {}, {}",
                        options.first().copied().unwrap_or_default(),
                        options.last().copied().unwrap_or_default()
                    ),
                });
            }
            write(settings, value);
        }
        Setting::StartingCamera => {
            settings.starting_camera = if value.is_empty() || value == "none" {
                Guid::NONE
            } else {
                Guid::from_text(value).ok_or_else(|| Rejection {
                    error: "bad_guid",
                    message: format!("{key} takes an entity Guid"),
                })?
            };
        }
    }
    Ok(())
}

/// Applies each `key=value` assignment to a copy of the settings; the failed
/// result of the first one that cannot be taken.
fn apply_assignments(
    settings: &mut SceneSettings,
    call: &Invocation,
    relative: &str,
) -> Result<(), Failure> {
    for index in 1..call.count() {
        let text = call.argument(index);
        let Some((key, value)) = text.split_once('=') else {
            return Err(Failure::about(
                ExitCode::Usage,
                "bad_assignment",
                "Write settings as <key>=<value>",
                relative,
                text,
            ));
        };
        let Some(spec) = find_setting(key) else {
            return Err(Failure::about(
                ExitCode::Validation,
                "unknown_setting",
                format!("No scene setting is named {key}"),
                relative,
                key,
            ));
        };
        if let Err(rejection) = assign(settings, spec, value) {
            return Err(Failure::about(
                ExitCode::Validation,
                rejection.error,
                rejection.message,
                relative,
                key,
            ));
        }
    }
    Ok(())
}

/// Reads a scene's settings, or changes the ones given as `key=value`.
fn scene_settings(context: &mut Context, call: &Invocation) -> OpResult {
    let address = match read_address(call.argument(0), false) {
        Ok(address) => address,
        Err(problem) => return problem.into(),
    };
    let handle = match context.document(&address.document) {
        Ok(handle) => handle,
        Err(problem) => return problem.into(),
    };
    let open = context.open_document(handle);
    let relative = open.located.relative.clone();
    if open.document.kind() != DocumentKind::Scene {
        return failed_at(
            ExitCode::Usage,
            "not_a_scene",
            "Only a scene carries settings",
            relative,
            "",
        );
    }
    let before = open.document.settings().clone();
    if call.count() < 2 {
        let mut current = read_settings(&before);
        current.set("address", relative);
        return fields(current);
    }
    let mut after = before.clone();
    if let Err(problem) = apply_assignments(&mut after, call, &relative) {
        return problem.into();
    }
    let mut out = read_settings(&after);
    out.set("address", relative);
    if context.options().dry_run {
        return dry_run(out, COMMAND_NAME);
    }
    if after == before {
        return fields(out);
    }
    context
        .open_document_mut(handle)
        .document
        .apply(Command::set_settings(after, COMMAND_NAME));
    saved(context, handle, out, COMMAND_NAME)
}
