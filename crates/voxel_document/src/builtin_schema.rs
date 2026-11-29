//! The component types the engine registers itself, in registration order.
//!
//! This table is the single source of truth for the engine's own types: the
//! editor, the command line and the engine's component registry all read it.

use voxel_math::Vec3;

use crate::property::{Color, PropertyType, PropertyValue};
use crate::schema::{ComponentSchema, EnumOption, PropertySchema, SchemaSet};

/// The key of the voxel model type.
pub const VOXEL_MODEL: &str = "voxel.model";
/// The key of the voxel body type.
pub const VOXEL_BODY: &str = "voxel.body";
/// The key of the camera type.
pub const CAMERA: &str = "voxel.camera";
/// The key of the directional light type.
pub const DIRECTIONAL_LIGHT: &str = "voxel.directional_light";
/// The key of the point light type.
pub const POINT_LIGHT: &str = "voxel.point_light";
/// The key of the spot light type.
pub const SPOT_LIGHT: &str = "voxel.spot_light";
/// The key of the audio source type.
pub const AUDIO_SOURCE: &str = "voxel.audio_source";
/// The key of the audio listener type.
pub const AUDIO_LISTENER: &str = "voxel.audio_listener";
/// The key of the audio zone type.
pub const AUDIO_ZONE: &str = "voxel.audio_zone";
/// The key of the animation player type.
pub const ANIMATION_PLAYER: &str = "voxel.animation_player";
/// The key of the particle emitter type.
pub const PARTICLE_EMITTER: &str = "voxel.particle_emitter";
/// The key of the interface panel type.
pub const UI_PANEL: &str = "voxel.ui_panel";
/// The key of the interface label type.
pub const UI_LABEL: &str = "voxel.ui_label";
/// The key of the interface texture rectangle type.
pub const UI_TEXTURE_RECT: &str = "voxel.ui_texture_rect";
/// The key of the interface progress bar type.
pub const UI_PROGRESS_BAR: &str = "voxel.ui_progress_bar";
/// The key of the interface slider type.
pub const UI_SLIDER: &str = "voxel.ui_slider";
/// The key of the interface button type.
pub const UI_BUTTON: &str = "voxel.ui_button";
/// The key of the interface check box type.
pub const UI_CHECK_BOX: &str = "voxel.ui_check_box";
/// The key of the interface line edit type.
pub const UI_LINE_EDIT: &str = "voxel.ui_line_edit";
/// The key of the interface box container type.
pub const UI_BOX_CONTAINER: &str = "voxel.ui_box_container";
/// The key of the interface margin container type.
pub const UI_MARGIN_CONTAINER: &str = "voxel.ui_margin_container";
/// The key of the interface centre container type.
pub const UI_CENTER_CONTAINER: &str = "voxel.ui_center_container";
/// The key of the interface grid container type.
pub const UI_GRID_CONTAINER: &str = "voxel.ui_grid_container";
/// The key of the interface panel container type.
pub const UI_PANEL_CONTAINER: &str = "voxel.ui_panel_container";
/// The key of the interface scroll container type.
pub const UI_SCROLL_CONTAINER: &str = "voxel.ui_scroll_container";
/// The key of the interface tab container type.
pub const UI_TAB_CONTAINER: &str = "voxel.ui_tab_container";

/// The category of every interface type.
pub const USER_INTERFACE_CATEGORY: &str = "Interface";

/// The most clips an animation player holds.
const MAX_CLIPS: u32 = 32;
/// The most tabs a tab container titles.
const MAX_TABS: u32 = 32;

/// A property whose type and default come from a value.
fn scalar(key: &str, label: &str, value: PropertyValue) -> PropertySchema {
    PropertySchema {
        key: key.to_owned(),
        label: label.to_owned(),
        kind: value.kind,
        default_value: value,
        ..PropertySchema::default()
    }
}

/// A boolean property.
fn flag(key: &str, label: &str, value: bool) -> PropertySchema {
    scalar(
        key,
        label,
        PropertyValue {
            boolean: value,
            ..PropertyValue::of_kind(PropertyType::Bool)
        },
    )
}

/// A string property.
fn text(key: &str, label: &str, value: &str) -> PropertySchema {
    scalar(
        key,
        label,
        PropertyValue {
            text: value.to_owned(),
            ..PropertyValue::of_kind(PropertyType::String)
        },
    )
}

/// A colour property.
fn colour(key: &str, label: &str, value: Color) -> PropertySchema {
    scalar(
        key,
        label,
        PropertyValue {
            color: value,
            ..PropertyValue::of_kind(PropertyType::Color)
        },
    )
}

/// An asset reference property with no asset.
fn asset(key: &str, label: &str) -> PropertySchema {
    scalar(key, label, PropertyValue::of_kind(PropertyType::AssetRef))
}

/// An integer property without a range.
fn plain_integer(key: &str, label: &str, value: i64) -> PropertySchema {
    scalar(
        key,
        label,
        PropertyValue {
            integer: value,
            ..PropertyValue::of_kind(PropertyType::Int)
        },
    )
}

/// An integer property with limits and a whole editing step.
fn integer(key: &str, label: &str, value: i64, minimum: f32, maximum: f32) -> PropertySchema {
    PropertySchema {
        minimum,
        maximum,
        step: 1.0,
        ..plain_integer(key, label, value)
    }
}

/// A float property with limits and an editing step.
fn number(
    key: &str,
    label: &str,
    value: f32,
    minimum: f32,
    maximum: f32,
    step: f32,
) -> PropertySchema {
    PropertySchema {
        minimum,
        maximum,
        step,
        ..scalar(
            key,
            label,
            PropertyValue {
                number: value,
                ..PropertyValue::of_kind(PropertyType::Float)
            },
        )
    }
}

/// A float property with limits and the default editing step.
fn unit_number(key: &str, label: &str, value: f32, minimum: f32, maximum: f32) -> PropertySchema {
    number(key, label, value, minimum, maximum, 0.01)
}

/// An enum property.
fn choice(key: &str, label: &str, options: &[(&str, &str)], value: &str) -> PropertySchema {
    PropertySchema {
        options: options
            .iter()
            .map(|(option_key, option_label)| EnumOption {
                key: (*option_key).to_owned(),
                label: (*option_label).to_owned(),
            })
            .collect(),
        ..scalar(
            key,
            label,
            PropertyValue {
                text: value.to_owned(),
                ..PropertyValue::of_kind(PropertyType::Enum)
            },
        )
    }
}

/// An array property of an element type with a size limit.
fn list(key: &str, label: &str, element_type: PropertyType, max_items: u32) -> PropertySchema {
    PropertySchema {
        element_type,
        max_items,
        ..scalar(key, label, PropertyValue::of_kind(PropertyType::Array))
    }
}

/// An engine type with its properties and no dependency rules.
fn engine_type(
    key: &str,
    label: &str,
    category: &str,
    properties: Vec<PropertySchema>,
) -> ComponentSchema {
    ComponentSchema {
        key: key.to_owned(),
        label: label.to_owned(),
        category: category.to_owned(),
        properties,
        ..ComponentSchema::default()
    }
}

/// The voxel model type.
fn voxel_model_type() -> ComponentSchema {
    engine_type(
        VOXEL_MODEL,
        "Voxel Model",
        "Voxel",
        vec![asset("asset", "Model"), text("object", "Object", "")],
    )
}

/// The voxel body type.
fn voxel_body_type() -> ComponentSchema {
    ComponentSchema {
        required_types: vec![VOXEL_MODEL.to_owned()],
        ..engine_type(
            VOXEL_BODY,
            "Voxel Body",
            "Voxel",
            vec![
                choice(
                    "mode",
                    "Mode",
                    &[
                        ("static", "Static"),
                        ("dynamic", "Dynamic"),
                        ("kinematic", "Kinematic"),
                    ],
                    "static",
                ),
                integer("anchor_below", "Anchor below", -1, -1.0, 255.0),
                flag("anchor_sides", "Anchor sides", false),
            ],
        )
    }
}

/// The camera type.
fn camera_type() -> ComponentSchema {
    engine_type(
        CAMERA,
        "Camera",
        "",
        vec![
            choice(
                "projection",
                "Projection",
                &[
                    ("perspective", "Perspective"),
                    ("orthographic", "Orthographic"),
                ],
                "perspective",
            ),
            number("fov_degrees", "Field of view", 75.0, 1.0, 179.0, 0.25),
            number("size", "Size", 1.0, 0.01, 1000.0, 0.05),
            number("z_near", "Near", 0.05, 0.001, 100.0, 0.01),
            number("z_far", "Far", 4000.0, 0.01, 100_000.0, 1.0),
            choice(
                "keep_aspect",
                "Keep aspect",
                &[("width", "Width"), ("height", "Height")],
                "height",
            ),
            number("h_offset", "H offset", 0.0, -100.0, 100.0, 0.01),
            number("v_offset", "V offset", 0.0, -100.0, 100.0, 0.01),
            flag("current", "Current", false),
        ],
    )
}

/// A light type that conflicts with the other light types.
fn light_type(key: &str, label: &str, properties: Vec<PropertySchema>) -> ComponentSchema {
    ComponentSchema {
        conflicting_types: [DIRECTIONAL_LIGHT, POINT_LIGHT, SPOT_LIGHT]
            .into_iter()
            .filter(|other| *other != key)
            .map(str::to_owned)
            .collect(),
        ..engine_type(key, label, "Light", properties)
    }
}

/// The directional light type.
fn directional_light_type() -> ComponentSchema {
    light_type(
        DIRECTIONAL_LIGHT,
        "Directional Light",
        vec![
            colour("color", "Colour", Color::default()),
            number("energy", "Energy", 1.0, 0.0, 1000.0, 0.05),
            number("angular_size", "Angular size", 1.0, 0.0, 30.0, 0.01),
            flag("shadow", "Shadow", true),
            flag("cloud_shadow", "Cloud shadow", true),
        ],
    )
}

/// The point light type.
fn point_light_type() -> ComponentSchema {
    light_type(
        POINT_LIGHT,
        "Point Light",
        vec![
            colour("color", "Colour", Color::default()),
            number("energy", "Energy", 1.0, 0.0, 1000.0, 0.05),
            number("range", "Range", 5.0, 0.01, 500.0, 0.05),
            number("size", "Size", 0.0, 0.0, 10.0, 0.01),
            flag("shadow", "Shadow", true),
        ],
    )
}

/// The spot light type.
fn spot_light_type() -> ComponentSchema {
    light_type(
        SPOT_LIGHT,
        "Spot Light",
        vec![
            colour("color", "Colour", Color::default()),
            number("energy", "Energy", 1.0, 0.0, 1000.0, 0.05),
            number("range", "Range", 5.0, 0.01, 500.0, 0.05),
            number("size", "Size", 0.0, 0.0, 10.0, 0.01),
            number("angle_degrees", "Angle", 45.0, 1.0, 89.0, 0.25),
            number("angle_blend", "Blend", 0.15, 0.0, 1.0, 0.005),
            flag("shadow", "Shadow", true),
        ],
    )
}

/// The audio source type.
fn audio_source_type() -> ComponentSchema {
    engine_type(
        AUDIO_SOURCE,
        "Audio Source",
        "Audio",
        vec![
            asset("resource", "Resource"),
            flag("autoplay", "Autoplay", false),
            flag("loop", "Loop", false),
            flag("spatial", "Spatial", true),
            choice(
                "bus",
                "Bus",
                &[
                    ("master", "Master"),
                    ("music", "Music"),
                    ("effects", "Effects"),
                    ("ambient", "Ambient"),
                    ("ui", "Interface"),
                ],
                "effects",
            ),
            number("gain", "Gain", 1.0, 0.0, 4.0, 0.01),
            number("pitch", "Pitch", 1.0, 0.01, 8.0, 0.01),
            number(
                "minimum_distance",
                "Minimum distance",
                1.0,
                0.01,
                1000.0,
                0.05,
            ),
            number(
                "maximum_distance",
                "Maximum distance",
                100.0,
                0.02,
                10000.0,
                0.5,
            ),
            choice(
                "attenuation",
                "Attenuation",
                &[
                    ("inverse", "Inverse distance"),
                    ("linear", "Linear"),
                    ("none", "None"),
                ],
                "inverse",
            ),
            number("cone_inner_degrees", "Cone inner", 360.0, 0.0, 360.0, 1.0),
            number("cone_outer_degrees", "Cone outer", 360.0, 0.0, 360.0, 1.0),
            number("cone_outer_gain", "Cone outer gain", 0.0, 0.0, 1.0, 0.01),
            flag("doppler", "Doppler", false),
            number("doppler_scale", "Doppler scale", 1.0, 0.0, 10.0, 0.05),
            unit_number("reverb_send", "Reverb send", 0.0, 0.0, 1.0),
            integer("priority", "Priority", 0, -128.0, 127.0),
            flag("occlusion", "Occlusion", true),
        ],
    )
}

/// The audio listener type.
fn audio_listener_type() -> ComponentSchema {
    engine_type(
        AUDIO_LISTENER,
        "Audio Listener",
        "Audio",
        vec![
            number("gain", "Gain", 1.0, 0.0, 4.0, 0.01),
            flag("active", "Active", true),
        ],
    )
}

/// The audio zone type.
fn audio_zone_type() -> ComponentSchema {
    engine_type(
        AUDIO_ZONE,
        "Audio Zone",
        "Audio",
        vec![
            scalar(
                "half_extents",
                "Half extents",
                PropertyValue {
                    vector: Vec3::new(2.0, 2.0, 2.0),
                    ..PropertyValue::of_kind(PropertyType::Vec3)
                },
            ),
            integer("priority", "Priority", 0, -128.0, 127.0),
            flag("exclusive", "Exclusive", false),
            number(
                "transition_distance",
                "Transition distance",
                1.0,
                0.01,
                100.0,
                0.05,
            ),
            unit_number("transition_seconds", "Transition time", 0.35, 0.0, 10.0),
            unit_number("reverb_send", "Reverb send", 0.0, 0.0, 1.0),
            number("reverb_decay", "Reverb decay", 1.2, 0.05, 12.0, 0.05),
            unit_number("reverb_damping", "Reverb damping", 0.5, 0.0, 1.0),
            unit_number(
                "high_frequency_damping",
                "High frequency damping",
                0.0,
                0.0,
                1.0,
            ),
            number("ambient_gain", "Ambient gain", 1.0, 0.0, 4.0, 0.01),
            asset("ambience", "Ambience"),
        ],
    )
}

/// The animation player type.
fn animation_player_type() -> ComponentSchema {
    engine_type(
        ANIMATION_PLAYER,
        "Animation Player",
        "Animation",
        vec![
            list("clips", "Clips", PropertyType::AssetRef, MAX_CLIPS),
            text("autoplay", "Autoplay", ""),
            unit_number("speed", "Speed", 1.0, -8.0, 8.0),
            unit_number("blend", "Blend", 0.0, 0.0, 4.0),
            unit_number("capture", "Capture", 0.0, 0.0, 4.0),
            text("root_motion", "Root motion", ""),
        ],
    )
}

/// The particle emitter type.
fn particle_emitter_type() -> ComponentSchema {
    engine_type(
        PARTICLE_EMITTER,
        "Particle Emitter",
        "Effects",
        vec![
            asset("effect", "Effect"),
            flag("emitting", "Emitting", true),
            unit_number("speed_scale", "Speed scale", 1.0, 0.0, 64.0),
            unit_number("amount_ratio", "Amount ratio", 1.0, 0.0, 1.0),
            colour("tint", "Tint", Color::default()),
            integer("seed", "Seed", 0, 0.0, 2_147_483_647.0),
        ],
    )
}

/// The anchor presets as enum options, led by the custom entry.
const PRESET_OPTIONS: [(&str, &str); 17] = [
    ("custom", "Custom"),
    ("top_left", "Top left"),
    ("top_right", "Top right"),
    ("bottom_left", "Bottom left"),
    ("bottom_right", "Bottom right"),
    ("center_left", "Centre left"),
    ("center_top", "Centre top"),
    ("center_right", "Centre right"),
    ("center_bottom", "Centre bottom"),
    ("center", "Centre"),
    ("left_wide", "Left wide"),
    ("top_wide", "Top wide"),
    ("right_wide", "Right wide"),
    ("bottom_wide", "Bottom wide"),
    ("vcenter_wide", "Centre wide"),
    ("hcenter_wide", "Middle wide"),
    ("full_rect", "Full rect"),
];

/// The sizing behaviours as enum options.
const SIZE_FLAG_OPTIONS: [(&str, &str); 5] = [
    ("fill", "Fill"),
    ("expand_fill", "Expand and fill"),
    ("shrink_begin", "Shrink to begin"),
    ("shrink_center", "Shrink to centre"),
    ("shrink_end", "Shrink to end"),
];

/// The left, centre and right alignments as enum options.
const HORIZONTAL_ALIGN_OPTIONS: [(&str, &str); 3] =
    [("left", "Left"), ("center", "Centre"), ("right", "Right")];

/// The layout, visibility, input and modulate properties every control has.
fn layout_properties() -> Vec<PropertySchema> {
    vec![
        choice("preset", "Anchors preset", &PRESET_OPTIONS, "custom"),
        unit_number("anchor_left", "Anchor left", 0.0, 0.0, 1.0),
        unit_number("anchor_top", "Anchor top", 0.0, 0.0, 1.0),
        unit_number("anchor_right", "Anchor right", 0.0, 0.0, 1.0),
        unit_number("anchor_bottom", "Anchor bottom", 0.0, 0.0, 1.0),
        number("offset_left", "Offset left", 0.0, -8192.0, 8192.0, 1.0),
        number("offset_top", "Offset top", 0.0, -8192.0, 8192.0, 1.0),
        number("offset_right", "Offset right", 0.0, -8192.0, 8192.0, 1.0),
        number("offset_bottom", "Offset bottom", 0.0, -8192.0, 8192.0, 1.0),
        number("min_width", "Minimum width", 0.0, 0.0, 8192.0, 1.0),
        number("min_height", "Minimum height", 0.0, 0.0, 8192.0, 1.0),
        choice(
            "h_size_flags",
            "Horizontal sizing",
            &SIZE_FLAG_OPTIONS,
            "fill",
        ),
        choice(
            "v_size_flags",
            "Vertical sizing",
            &SIZE_FLAG_OPTIONS,
            "fill",
        ),
        unit_number("stretch_ratio", "Stretch ratio", 1.0, 0.0, 64.0),
        flag("visible", "Visible", true),
        flag("clip_contents", "Clip contents", false),
        choice(
            "mouse_filter",
            "Mouse filter",
            &[("stop", "Stop"), ("pass", "Pass"), ("ignore", "Ignore")],
            "stop",
        ),
        choice(
            "focus_mode",
            "Focus mode",
            &[("none", "None"), ("click", "Click"), ("all", "All")],
            "none",
        ),
        colour("modulate", "Modulate", Color::new(1.0, 1.0, 1.0)),
        unit_number("opacity", "Opacity", 1.0, 0.0, 1.0),
        text("theme_type", "Theme variation", ""),
    ]
}

/// An interface type with the shared layout properties followed by its own.
fn widget_type(key: &str, label: &str, own: Vec<PropertySchema>) -> ComponentSchema {
    let mut properties = layout_properties();
    properties.extend(own);
    engine_type(key, label, USER_INTERFACE_CATEGORY, properties)
}

/// A font size property of a control.
fn font_size() -> PropertySchema {
    number("font_size", "Font size", 0.0, 0.0, 256.0, 1.0)
}

/// A value range property of a progress bar or slider.
fn range_value(key: &str, label: &str, value: f32) -> PropertySchema {
    number(key, label, value, -1.0e6, 1.0e6, 1.0)
}

/// A margin property of a margin container.
fn margin(key: &str, label: &str) -> PropertySchema {
    number(key, label, 0.0, 0.0, 4096.0, 1.0)
}

/// The interface types, each conflicting with every other.
fn ui_types() -> Vec<ComponentSchema> {
    let mut types = vec![
        widget_type(UI_PANEL, "Panel", Vec::new()),
        widget_type(
            UI_LABEL,
            "Label",
            vec![
                text("text", "Text", "Label"),
                choice(
                    "align",
                    "Horizontal alignment",
                    &HORIZONTAL_ALIGN_OPTIONS,
                    "left",
                ),
                choice(
                    "valign",
                    "Vertical alignment",
                    &[("top", "Top"), ("center", "Centre"), ("bottom", "Bottom")],
                    "top",
                ),
                font_size(),
                flag("override_color", "Override colour", false),
                colour("color", "Colour", Color::new(0.88, 0.90, 0.93)),
            ],
        ),
        widget_type(
            UI_PROGRESS_BAR,
            "Progress Bar",
            vec![
                range_value("minimum", "Minimum", 0.0),
                range_value("maximum", "Maximum", 100.0),
                range_value("value", "Value", 0.0),
                choice(
                    "fill_mode",
                    "Fill mode",
                    &[
                        ("begin_to_end", "Begin to end"),
                        ("end_to_begin", "End to begin"),
                        ("top_to_bottom", "Top to bottom"),
                        ("bottom_to_top", "Bottom to top"),
                    ],
                    "begin_to_end",
                ),
                flag("show_percentage", "Show percentage", true),
            ],
        ),
        widget_type(
            UI_SLIDER,
            "Slider",
            vec![
                flag("vertical", "Vertical", false),
                range_value("minimum", "Minimum", 0.0),
                range_value("maximum", "Maximum", 100.0),
                unit_number("step", "Step", 1.0, 0.0, 1.0e6),
                range_value("value", "Value", 0.0),
            ],
        ),
        widget_type(
            UI_BUTTON,
            "Button",
            vec![
                text("text", "Text", "Button"),
                flag("disabled", "Disabled", false),
                flag("toggle_mode", "Toggle mode", false),
                flag("pressed", "Pressed", false),
                choice("align", "Alignment", &HORIZONTAL_ALIGN_OPTIONS, "center"),
                font_size(),
            ],
        ),
        widget_type(
            UI_CHECK_BOX,
            "Check Box",
            vec![
                text("text", "Text", "Check"),
                flag("pressed", "Checked", false),
                flag("disabled", "Disabled", false),
                font_size(),
            ],
        ),
        widget_type(
            UI_LINE_EDIT,
            "Line Edit",
            vec![
                text("text", "Text", ""),
                text("placeholder", "Placeholder", ""),
                flag("editable", "Editable", true),
                flag("secret", "Secret", false),
                plain_integer("max_length", "Maximum length", 0),
                font_size(),
            ],
        ),
        widget_type(
            UI_BOX_CONTAINER,
            "Box Container",
            vec![
                flag("vertical", "Vertical", true),
                number("separation", "Separation", -1.0, -1.0, 512.0, 1.0),
            ],
        ),
        widget_type(
            UI_MARGIN_CONTAINER,
            "Margin Container",
            vec![
                margin("margin_left", "Left"),
                margin("margin_top", "Top"),
                margin("margin_right", "Right"),
                margin("margin_bottom", "Bottom"),
            ],
        ),
        widget_type(UI_CENTER_CONTAINER, "Centre Container", Vec::new()),
        widget_type(UI_PANEL_CONTAINER, "Panel Container", Vec::new()),
        widget_type(
            UI_GRID_CONTAINER,
            "Grid Container",
            vec![
                plain_integer("columns", "Columns", 1),
                number("h_separation", "Column separation", 6.0, 0.0, 512.0, 1.0),
                number("v_separation", "Row separation", 6.0, 0.0, 512.0, 1.0),
            ],
        ),
        widget_type(
            UI_SCROLL_CONTAINER,
            "Scroll Container",
            vec![
                flag("horizontal", "Horizontal scrolling", true),
                flag("vertical", "Vertical scrolling", true),
            ],
        ),
        widget_type(
            UI_TAB_CONTAINER,
            "Tab Container",
            vec![
                list("tabs", "Tab titles", PropertyType::String, MAX_TABS),
                plain_integer("current", "Current tab", 0),
            ],
        ),
    ];
    let keys: Vec<String> = types.iter().map(|schema| schema.key.clone()).collect();
    for schema in &mut types {
        schema.conflicting_types = keys
            .iter()
            .filter(|other| **other != schema.key)
            .cloned()
            .collect();
    }
    types
}

/// Whether a type key names an interface container.
pub fn is_ui_container(key: &str) -> bool {
    matches!(
        key,
        UI_BOX_CONTAINER
            | UI_MARGIN_CONTAINER
            | UI_CENTER_CONTAINER
            | UI_GRID_CONTAINER
            | UI_PANEL_CONTAINER
            | UI_SCROLL_CONTAINER
            | UI_TAB_CONTAINER
    )
}

/// The component types the engine registers, in registration order.
pub fn builtin_schemas() -> Vec<ComponentSchema> {
    let mut types = vec![
        voxel_model_type(),
        voxel_body_type(),
        camera_type(),
        directional_light_type(),
        point_light_type(),
        spot_light_type(),
        audio_source_type(),
        audio_listener_type(),
        audio_zone_type(),
        animation_player_type(),
        particle_emitter_type(),
    ];
    types.extend(ui_types());
    types
}

impl SchemaSet {
    /// A set holding the engine's built-in component types.
    pub fn builtin() -> Self {
        Self {
            types: builtin_schemas(),
        }
    }
}
