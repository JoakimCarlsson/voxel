//! The scene settings section of the inspector: environment, physics and
//! general settings of a scene document, edited as one undo entry per gesture.

use std::rc::Rc;

use voxel_document::builtin_schema::CAMERA;
use voxel_document::{
    AmbientSource, BackgroundMode, Color, ExposureMode, SceneSettings, SkyModel, Tonemapper,
};
use voxel_gui::{NumberFormat, PropertyRow, ValueRange, property_row, property_table};
use voxel_math::Vec3;

use super::inspector::{Message as InspectorMessage, message};
use super::property_table::RowContext;
use super::property_table_edit::Step;
use crate::app::message::Message;

/// An edit of the scene settings, as a function that applies it.
#[derive(Clone)]
pub struct SettingsEdit(pub Rc<dyn Fn(&mut SceneSettings)>);

impl SettingsEdit {
    /// An edit from a function.
    pub fn new(apply: impl Fn(&mut SceneSettings) + 'static) -> Self {
        Self(Rc::new(apply))
    }

    /// Applies the edit.
    pub fn apply(&self, settings: &mut SceneSettings) {
        (self.0)(settings);
    }
}

/// The message that carries a step of a settings edit.
fn settings_message(step: Step<SettingsEdit>) -> Message {
    message(InspectorMessage::Settings { step })
}

/// Builds the rows of one group of settings.
struct Group<'a> {
    /// The row builder.
    cx: &'a RowContext<'a>,
    /// The id prefix of the group's widgets.
    prefix: &'a str,
    /// The rows so far.
    rows: Vec<PropertyRow<Message>>,
}

impl<'a> Group<'a> {
    /// An empty group.
    fn new(cx: &'a RowContext<'a>, prefix: &'a str) -> Self {
        Self {
            cx,
            prefix,
            rows: Vec::new(),
        }
    }

    /// The id of a widget of the group.
    fn id(&self, label: &str) -> String {
        format!("settings/{}/{}", self.prefix, label)
    }

    /// A number row.
    fn float(
        &mut self,
        label: &str,
        value: f32,
        range: (f32, f32),
        speed: f32,
        format: &str,
        set: fn(&mut SceneSettings, f32),
    ) {
        let widget = self.cx.number(
            &self.id(label),
            f64::from(value),
            f64::from(speed),
            ValueRange::between(f64::from(range.0), f64::from(range.1)),
            NumberFormat::parse(format),
            move |step| {
                settings_message(
                    step.map(|number| SettingsEdit::new(move |s| set(s, number as f32))),
                )
            },
        );
        self.rows.push(property_row(label, widget));
    }

    /// A whole number row.
    fn count(
        &mut self,
        label: &str,
        value: u32,
        range: (u32, u32),
        set: fn(&mut SceneSettings, u32),
    ) {
        let widget = self.cx.number(
            &self.id(label),
            f64::from(value),
            1.0,
            ValueRange::between(f64::from(range.0), f64::from(range.1)),
            NumberFormat::integer(),
            move |step| {
                settings_message(
                    step.map(|number| SettingsEdit::new(move |s| set(s, number as u32))),
                )
            },
        );
        self.rows.push(property_row(label, widget));
    }

    /// A check box row.
    fn flag(&mut self, label: &str, value: bool, set: fn(&mut SceneSettings, bool)) {
        let widget = self.cx.toggle(value, move |on| {
            settings_message(Step::Changed(SettingsEdit::new(move |s| set(s, on))))
        });
        self.rows.push(property_row(label, widget));
    }

    /// A vector row.
    fn vector(&mut self, label: &str, value: Vec3, speed: f32, set: fn(&mut SceneSettings, Vec3)) {
        let widget = self
            .cx
            .vector(&self.id(label), value, f64::from(speed), move |step| {
                settings_message(step.map(|vector| SettingsEdit::new(move |s| set(s, vector))))
            });
        self.rows.push(property_row(label, widget));
    }

    /// A colour row.
    fn color(&mut self, label: &str, value: Color, set: fn(&mut SceneSettings, Color)) {
        let widget = self.cx.color(&self.id(label), value, move |step| {
            settings_message(step.map(|color| SettingsEdit::new(move |s| set(s, color))))
        });
        self.rows.push(property_row(label, widget));
    }

    /// A choice among labelled options.
    fn choose(
        &mut self,
        label: &str,
        options: &[&str],
        selected: usize,
        set: fn(&mut SceneSettings, usize),
    ) {
        let items = options.iter().map(|option| (*option).to_owned()).collect();
        let widget = self
            .cx
            .choice(&self.id(label), items, Some(selected), move |index| {
                settings_message(Step::Changed(SettingsEdit::new(move |s| set(s, index))))
            });
        self.rows.push(property_row(label, widget));
    }

    /// The rows as a table.
    fn finish(self) -> Box<dyn voxel_gui::Element<Message>> {
        Box::new(property_table(self.rows))
    }
}

/// The index of a two-option value.
const fn second(is_second: bool) -> usize {
    if is_second { 1 } else { 0 }
}

/// The shadow rows.
fn shadows(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "shadows");
    let environment = &settings.environment;
    group.flag("Soft shadows", environment.soft_shadows_enabled, |s, v| {
        s.environment.soft_shadows_enabled = v;
    });
    if environment.soft_shadows_enabled {
        group.float(
            "Softness",
            environment.shadow_softness,
            (0.0, 4.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.shadow_softness = v;
            },
        );
    }
    group.finish()
}

/// The temporal anti-aliasing rows.
fn taa(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "taa");
    let environment = &settings.environment;
    group.flag("Enabled", environment.taa_enabled, |s, v| {
        s.environment.taa_enabled = v;
    });
    if environment.taa_enabled {
        group.float(
            "History weight",
            environment.taa_history_weight,
            (0.0, 0.95),
            0.01,
            "%.2f",
            |s, v| s.environment.taa_history_weight = v,
        );
    }
    group.finish()
}

/// The bloom rows.
fn bloom(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "bloom");
    let environment = &settings.environment;
    group.flag("Enabled", environment.bloom_enabled, |s, v| {
        s.environment.bloom_enabled = v;
    });
    if environment.bloom_enabled {
        group.float(
            "Threshold",
            environment.bloom_threshold,
            (0.0, 100.0),
            0.05,
            "%.3f",
            |s, v| {
                s.environment.bloom_threshold = v;
            },
        );
        group.float(
            "Intensity",
            environment.bloom_intensity,
            (0.0, 1.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.bloom_intensity = v;
            },
        );
    }
    group.finish()
}

/// The depth of field rows.
fn depth_of_field(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "depth_of_field");
    let depth_of_field = &settings.environment.depth_of_field;
    group.flag("Enabled", depth_of_field.enabled, |s, v| {
        s.environment.depth_of_field.enabled = v;
    });
    if depth_of_field.enabled {
        group.flag("Auto focus", depth_of_field.auto_focus, |s, v| {
            s.environment.depth_of_field.auto_focus = v;
        });
        if !depth_of_field.auto_focus {
            group.float(
                "Focus distance",
                depth_of_field.focus_distance,
                (0.1, 10_000.0),
                0.05,
                "%.2f",
                |s, v| s.environment.depth_of_field.focus_distance = v,
            );
        }
        group.float(
            "Aperture",
            depth_of_field.aperture,
            (0.0, 1.0),
            0.001,
            "%.3f",
            |s, v| s.environment.depth_of_field.aperture = v,
        );
        group.float(
            "Max radius",
            depth_of_field.max_radius,
            (1.0, 32.0),
            0.1,
            "%.1f",
            |s, v| s.environment.depth_of_field.max_radius = v,
        );
    }
    group.finish()
}

/// The motion blur rows.
fn motion_blur(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "motion_blur");
    let motion_blur = &settings.environment.motion_blur;
    group.flag("Enabled", motion_blur.enabled, |s, v| {
        s.environment.motion_blur.enabled = v;
    });
    if motion_blur.enabled {
        group.float(
            "Shutter",
            motion_blur.shutter,
            (0.0, 1.0),
            0.01,
            "%.2f",
            |s, v| s.environment.motion_blur.shutter = v,
        );
    }
    group.finish()
}

/// The fog rows.
fn fog(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "fog");
    let fog = &settings.environment.fog;
    group.flag("Enabled", fog.enabled, |s, v| s.environment.fog.enabled = v);
    if fog.enabled {
        group.color("Colour", fog.color, |s, v| s.environment.fog.color = v);
        group.float("Density", fog.density, (0.0, 2.0), 0.001, "%.4f", |s, v| {
            s.environment.fog.density = v;
        });
        group.float(
            "Height",
            fog.height,
            (-1000.0, 1000.0),
            0.05,
            "%.2f m",
            |s, v| {
                s.environment.fog.height = v;
            },
        );
        group.float(
            "Falloff",
            fog.falloff,
            (0.0, 10.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.fog.falloff = v;
            },
        );
        group.float(
            "Forward scattering",
            fog.anisotropy,
            (-0.95, 0.95),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.fog.anisotropy = v;
            },
        );
        group.float(
            "Distance",
            fog.distance,
            (1.0, 5000.0),
            0.5,
            "%.1f m",
            |s, v| {
                s.environment.fog.distance = v;
            },
        );
        group.float("Ambient", fog.ambient, (0.0, 10.0), 0.01, "%.3f", |s, v| {
            s.environment.fog.ambient = v;
        });
    }
    group.finish()
}

/// The cloud rows.
fn clouds(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "clouds");
    let clouds = &settings.environment.clouds;
    group.flag("Enabled", clouds.enabled, |s, v| {
        s.environment.clouds.enabled = v
    });
    if clouds.enabled {
        group.float(
            "Coverage",
            clouds.coverage,
            (0.0, 1.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.clouds.coverage = v;
            },
        );
        group.float(
            "Density",
            clouds.density,
            (0.0, 10.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.clouds.density = v;
            },
        );
        group.float("Type", clouds.kind, (0.0, 1.0), 0.005, "%.3f", |s, v| {
            s.environment.clouds.kind = v;
        });
        group.float(
            "Bottom",
            clouds.bottom,
            (0.0, 20000.0),
            10.0,
            "%.0f m",
            |s, v| {
                s.environment.clouds.bottom = v;
            },
        );
        group.float(
            "Thickness",
            clouds.thickness,
            (100.0, 10000.0),
            10.0,
            "%.0f m",
            |s, v| {
                s.environment.clouds.thickness = v;
            },
        );
        group.float(
            "Erosion",
            clouds.erosion,
            (0.0, 1.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.clouds.erosion = v;
            },
        );
        group.vector("Wind", clouds.wind, 0.1, |s, v| {
            s.environment.clouds.wind = v
        });
        group.float(
            "Shadow",
            clouds.shadow,
            (0.0, 1.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.clouds.shadow = v;
            },
        );
        group.float(
            "Shadow extent",
            clouds.shadow_extent,
            (10.0, 100_000.0),
            10.0,
            "%.0f m",
            |s, v| s.environment.clouds.shadow_extent = v,
        );
        group.float(
            "Shape scale",
            clouds.shape_scale,
            (10.0, 100_000.0),
            10.0,
            "%.0f m",
            |s, v| s.environment.clouds.shape_scale = v,
        );
        group.float(
            "Detail scale",
            clouds.detail_scale,
            (10.0, 100_000.0),
            10.0,
            "%.0f m",
            |s, v| s.environment.clouds.detail_scale = v,
        );
        group.float(
            "Weather scale",
            clouds.weather_scale,
            (10.0, 500_000.0),
            50.0,
            "%.0f m",
            |s, v| s.environment.clouds.weather_scale = v,
        );
        group.float(
            "Extinction",
            clouds.extinction,
            (0.0, 1.0),
            0.001,
            "%.3f /m",
            |s, v| {
                s.environment.clouds.extinction = v;
            },
        );
        group.float(
            "Forward scattering",
            clouds.forward_scattering,
            (-0.95, 0.95),
            0.01,
            "%.3f",
            |s, v| s.environment.clouds.forward_scattering = v,
        );
        group.float(
            "Back scattering",
            clouds.back_scattering,
            (-0.95, 0.95),
            0.01,
            "%.3f",
            |s, v| s.environment.clouds.back_scattering = v,
        );
        group.float(
            "Back weight",
            clouds.back_weight,
            (0.0, 1.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.clouds.back_weight = v;
            },
        );
        group.float(
            "Sun scale",
            clouds.sun_scale,
            (0.0, 20.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.clouds.sun_scale = v;
            },
        );
        group.float(
            "Ambient scale",
            clouds.ambient_scale,
            (0.0, 20.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.clouds.ambient_scale = v;
            },
        );
        group.float(
            "Ambient dimming",
            clouds.ambient_dimming,
            (0.0, 1.0),
            0.01,
            "%.3f",
            |s, v| s.environment.clouds.ambient_dimming = v,
        );
    }
    group.finish()
}

/// The physical atmosphere rows.
fn atmosphere(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "atmosphere");
    let air = &settings.environment.atmosphere;
    group.float(
        "Planet radius",
        air.planet_radius,
        (1000.0, 1e8),
        1000.0,
        "%.0f m",
        |s, v| {
            s.environment.atmosphere.planet_radius = v;
        },
    );
    group.float(
        "Height",
        air.height,
        (100.0, 1e6),
        100.0,
        "%.0f m",
        |s, v| {
            s.environment.atmosphere.height = v;
        },
    );
    group.vector(
        "Rayleigh",
        Vec3::new(air.rayleigh.r, air.rayleigh.g, air.rayleigh.b),
        0.01,
        |s, v| s.environment.atmosphere.rayleigh = Color::new(v.x, v.y, v.z),
    );
    group.float(
        "Rayleigh height",
        air.rayleigh_height,
        (1.0, 1e6),
        10.0,
        "%.0f m",
        |s, v| {
            s.environment.atmosphere.rayleigh_height = v;
        },
    );
    group.float(
        "Mie height",
        air.mie_height,
        (1.0, 1e6),
        10.0,
        "%.0f m",
        |s, v| {
            s.environment.atmosphere.mie_height = v;
        },
    );
    group.float(
        "Mie anisotropy",
        air.mie_anisotropy,
        (-0.95, 0.95),
        0.01,
        "%.3f",
        |s, v| {
            s.environment.atmosphere.mie_anisotropy = v;
        },
    );
    group.float("Ozone", air.ozone, (0.0, 20.0), 0.01, "%.3f", |s, v| {
        s.environment.atmosphere.ozone = v;
    });
    group.finish()
}

/// The sky rows of the background and ambient groups.
fn sky(group: &mut Group<'_>, environment: &voxel_document::EnvironmentSettings) {
    group.choose(
        "Sky model",
        &["gradient", "physical"],
        second(environment.sky_model == SkyModel::Physical),
        |s, index| {
            s.environment.sky_model = if index == 1 {
                SkyModel::Physical
            } else {
                SkyModel::Gradient
            };
        },
    );
    if environment.sky_model == SkyModel::Physical {
        group.float(
            "Haze",
            environment.sky_haze,
            (0.0, 10.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.sky_haze = v;
            },
        );
        group.color("Ground albedo", environment.sky_ground, |s, v| {
            s.environment.sky_ground = v;
        });
    } else {
        group.color("Sky top", environment.sky_top, |s, v| {
            s.environment.sky_top = v
        });
        group.color("Sky horizon", environment.sky_horizon, |s, v| {
            s.environment.sky_horizon = v;
        });
        group.color("Sky ground", environment.sky_ground, |s, v| {
            s.environment.sky_ground = v;
        });
    }
    group.float(
        "Sky energy",
        environment.sky_energy,
        (0.0, 100.0),
        0.01,
        "%.3f",
        |s, v| {
            s.environment.sky_energy = v;
        },
    );
    group.float(
        "Star energy",
        environment.star_energy,
        (0.0, 100.0),
        0.01,
        "%.3f",
        |s, v| {
            s.environment.star_energy = v;
        },
    );
    group.vector("Star axis", environment.star_axis, 0.01, |s, v| {
        s.environment.star_axis = v;
    });
    group.float(
        "Star rotation",
        environment.star_rotation,
        (-360.0, 360.0),
        0.5,
        "%.1f deg",
        |s, v| s.environment.star_rotation = v,
    );
}

/// The background and sky rows.
fn background(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "background");
    let environment = &settings.environment;
    group.choose(
        "Mode",
        &["color", "sky"],
        second(environment.background_mode == BackgroundMode::Sky),
        |s, index| {
            s.environment.background_mode = if index == 1 {
                BackgroundMode::Sky
            } else {
                BackgroundMode::Color
            };
        },
    );
    if environment.background_mode == BackgroundMode::Color {
        group.color("Colour", environment.background, |s, v| {
            s.environment.background = v
        });
    }
    if environment.background_mode == BackgroundMode::Sky
        || environment.ambient_source == AmbientSource::Sky
    {
        sky(&mut group, environment);
    }
    group.finish()
}

/// The ambient light rows.
fn ambient(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "ambient");
    let environment = &settings.environment;
    group.choose(
        "Source",
        &["color", "sky"],
        second(environment.ambient_source == AmbientSource::Sky),
        |s, index| {
            s.environment.ambient_source = if index == 1 {
                AmbientSource::Sky
            } else {
                AmbientSource::Color
            };
        },
    );
    if environment.ambient_source == AmbientSource::Color {
        group.color("Colour", environment.ambient, |s, v| {
            s.environment.ambient = v
        });
    }
    group.float(
        "Energy",
        environment.ambient_energy,
        (0.0, 100.0),
        0.01,
        "%.3f",
        |s, v| {
            s.environment.ambient_energy = v;
        },
    );
    group.finish()
}

/// The ambient occlusion rows.
fn occlusion(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "occlusion");
    let environment = &settings.environment;
    group.flag("Enabled", environment.ambient_occlusion, |s, v| {
        s.environment.ambient_occlusion = v;
    });
    if environment.ambient_occlusion {
        group.float(
            "Distance",
            environment.ambient_occlusion_distance,
            (0.1, 50.0),
            0.05,
            "%.3f",
            |s, v| s.environment.ambient_occlusion_distance = v,
        );
        group.float(
            "Intensity",
            environment.ambient_occlusion_intensity,
            (0.0, 1.0),
            0.01,
            "%.3f",
            |s, v| s.environment.ambient_occlusion_intensity = v,
        );
    }
    group.finish()
}

/// The exposure and tone mapping rows.
fn exposure(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "exposure");
    let environment = &settings.environment;
    let automatic = environment.exposure_mode == ExposureMode::Auto;
    group.choose(
        "Mode",
        &["manual", "auto"],
        second(automatic),
        |s, index| {
            s.environment.exposure_mode = if index == 1 {
                ExposureMode::Auto
            } else {
                ExposureMode::Manual
            };
        },
    );
    group.float(
        if automatic {
            "Compensation"
        } else {
            "Exposure"
        },
        environment.exposure,
        (0.001, 100.0),
        0.01,
        "%.3f",
        |s, v| s.environment.exposure = v,
    );
    if automatic {
        let adaptation = &environment.auto_exposure;
        group.float(
            "Minimum",
            adaptation.minimum,
            (0.001, 100.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.auto_exposure.minimum = v;
            },
        );
        group.float(
            "Maximum",
            adaptation.maximum,
            (0.001, 1000.0),
            0.01,
            "%.3f",
            |s, v| {
                s.environment.auto_exposure.maximum = v;
            },
        );
        group.float(
            "Speed",
            adaptation.speed,
            (0.0, 20.0),
            0.01,
            "%.2f /s",
            |s, v| {
                s.environment.auto_exposure.speed = v;
            },
        );
        group.float(
            "Key",
            adaptation.key,
            (0.001, 4.0),
            0.005,
            "%.3f",
            |s, v| {
                s.environment.auto_exposure.key = v;
            },
        );
    }
    group.choose(
        "Tone mapper",
        &["linear", "aces", "exponential"],
        environment.tonemapper as usize,
        |s, index| {
            s.environment.tonemapper = match index {
                0 => Tonemapper::Linear,
                1 => Tonemapper::Aces,
                _ => Tonemapper::Exponential,
            };
        },
    );
    group.float(
        "Saturation",
        environment.saturation,
        (0.0, 4.0),
        0.01,
        "%.2f",
        |s, v| s.environment.saturation = v,
    );
    group.color("Colour balance", environment.color_balance, |s, v| {
        s.environment.color_balance = v;
    });
    group.float(
        "Gamma",
        environment.gamma,
        (0.1, 4.0),
        0.01,
        "%.2f",
        |s, v| s.environment.gamma = v,
    );
    group.finish()
}

/// The simulation rows of the physics settings.
fn simulation(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "simulation");
    let physics = &settings.physics;
    group.vector("Gravity", physics.gravity, 0.05, |s, v| {
        s.physics.gravity = v
    });
    group.float(
        "Fixed step",
        physics.fixed_step_seconds,
        (0.001, 0.1),
        0.0001,
        "%.4f s",
        |s, v| {
            s.physics.fixed_step_seconds = v;
        },
    );
    group.count("Substeps", physics.substeps, (1, 32), |s, v| {
        s.physics.substeps = v
    });
    group.count(
        "Max steps per frame",
        physics.max_steps_per_frame,
        (1, 16),
        |s, v| {
            s.physics.max_steps_per_frame = v;
        },
    );
    group.flag(
        "Continuous collision",
        physics.continuous_enabled,
        |s, v| {
            s.physics.continuous_enabled = v;
        },
    );
    group.finish()
}

/// The contact rows of the physics settings.
fn contacts(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "contacts");
    let physics = &settings.physics;
    group.float(
        "Contact hertz",
        physics.contact_hertz,
        (1.0, 240.0),
        0.5,
        "%.1f Hz",
        |s, v| {
            s.physics.contact_hertz = v;
        },
    );
    group.float(
        "Damping ratio",
        physics.contact_damping_ratio,
        (0.0, 100.0),
        0.1,
        "%.3f",
        |s, v| s.physics.contact_damping_ratio = v,
    );
    group.float(
        "Push-out speed",
        physics.contact_push_out_speed,
        (0.0, 100.0),
        0.05,
        "%.2f m/s",
        |s, v| s.physics.contact_push_out_speed = v,
    );
    group.float(
        "Restitution threshold",
        physics.restitution_threshold,
        (0.0, 100.0),
        0.05,
        "%.2f m/s",
        |s, v| s.physics.restitution_threshold = v,
    );
    group.float(
        "Linear slop",
        physics.linear_slop,
        (0.0, 0.1),
        0.0005,
        "%.4f m",
        |s, v| {
            s.physics.linear_slop = v;
        },
    );
    group.finish()
}

/// The sleeping rows of the physics settings.
fn sleeping(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "sleeping");
    let physics = &settings.physics;
    group.flag("Sleeping", physics.sleeping_enabled, |s, v| {
        s.physics.sleeping_enabled = v
    });
    group.float(
        "Linear threshold",
        physics.sleep_velocity_threshold,
        (0.0, 10.0),
        0.005,
        "%.3f m/s",
        |s, v| s.physics.sleep_velocity_threshold = v,
    );
    group.float(
        "Angular threshold",
        physics.sleep_angular_velocity_threshold,
        (0.0, 10.0),
        0.005,
        "%.3f rad/s",
        |s, v| s.physics.sleep_angular_velocity_threshold = v,
    );
    group.float(
        "Time to sleep",
        physics.time_to_sleep,
        (0.0, 60.0),
        0.05,
        "%.2f s",
        |s, v| {
            s.physics.time_to_sleep = v;
        },
    );
    group.finish()
}

/// The destruction and start camera rows of the general settings.
fn general(cx: &RowContext<'_>, settings: &SceneSettings) -> Box<dyn voxel_gui::Element<Message>> {
    let mut group = Group::new(cx, "general");
    group.flag("Destruction", settings.destruction.enabled, |s, v| {
        s.destruction.enabled = v;
    });
    group.float(
        "Impact speed",
        settings.destruction.minimum_impact_speed,
        (0.0, 100.0),
        0.05,
        "%.3f",
        |s, v| s.destruction.minimum_impact_speed = v,
    );
    let cameras: Vec<(voxel_document::Guid, String)> = cx
        .editor()
        .documents
        .current()
        .map(|document| {
            document
                .content()
                .entities
                .iter()
                .filter(|entity| entity.find_component(CAMERA).is_some())
                .map(|entity| (entity.id, entity.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut ids = vec![voxel_document::Guid::NONE];
    let mut labels = vec!["none".to_owned()];
    for (id, name) in cameras {
        ids.push(id);
        labels.push(name);
    }
    let selected = ids
        .iter()
        .position(|id| *id == settings.starting_camera)
        .unwrap_or(0);
    let widget = cx.choice(
        &group.id("Start camera"),
        labels,
        Some(selected),
        move |index| {
            let chosen = ids
                .get(index)
                .copied()
                .unwrap_or(voxel_document::Guid::NONE);
            settings_message(Step::Changed(SettingsEdit::new(move |s| {
                s.starting_camera = chosen;
            })))
        },
    );
    group.rows.push(property_row("Start camera", widget));
    group.finish()
}

/// The groups of the scene settings in the order the inspector lists them:
/// each is a key, a title, whether it starts open, and its table.
pub fn groups(
    cx: &RowContext<'_>,
    settings: &SceneSettings,
) -> Vec<(
    &'static str,
    &'static str,
    Box<dyn voxel_gui::Element<Message>>,
)> {
    let mut list = vec![
        ("env.shadows", "Shadows", shadows(cx, settings)),
        ("env.taa", "TAA", taa(cx, settings)),
        ("env.bloom", "Bloom", bloom(cx, settings)),
        (
            "env.depth_of_field",
            "Depth of Field",
            depth_of_field(cx, settings),
        ),
        ("env.motion_blur", "Motion Blur", motion_blur(cx, settings)),
        ("env.fog", "Fog", fog(cx, settings)),
        ("env.clouds", "Clouds", clouds(cx, settings)),
    ];
    if settings.environment.sky_model == SkyModel::Physical {
        list.push(("env.atmosphere", "Atmosphere", atmosphere(cx, settings)));
    }
    list.extend([
        (
            "env.background",
            "Background & Sky",
            background(cx, settings),
        ),
        ("env.ambient", "Ambient Light", ambient(cx, settings)),
        (
            "env.occlusion",
            "Ambient Occlusion",
            occlusion(cx, settings),
        ),
        (
            "env.exposure",
            "Exposure & Tone Mapping",
            exposure(cx, settings),
        ),
        ("physics.simulation", "Simulation", simulation(cx, settings)),
        ("physics.contacts", "Contacts", contacts(cx, settings)),
        ("physics.sleeping", "Sleeping", sleeping(cx, settings)),
        ("general", "General Settings", general(cx, settings)),
    ]);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A float edit sets the field it was built for.
    #[test]
    fn edits_apply_to_settings() {
        let mut settings = SceneSettings::default();
        let edit = SettingsEdit::new(|s| s.physics.substeps = 7);
        edit.apply(&mut settings);
        assert_eq!(settings.physics.substeps, 7);
    }

    /// The physical sky adds the atmosphere group.
    #[test]
    fn atmosphere_follows_the_sky_model() {
        let theme = voxel_gui::Theme::dark(voxel_gui::Accent::Amber);
        let context = crate::app::context::EditorContext::default();
        let states = super::super::inspector_state::WidgetStates::default();
        let cx = RowContext::new(&theme, &context, &states);
        let mut settings = SceneSettings::default();
        settings.environment.sky_model = SkyModel::Gradient;
        let plain = groups(&cx, &settings).len();
        settings.environment.sky_model = SkyModel::Physical;
        assert_eq!(groups(&cx, &settings).len(), plain + 1);
    }
}
