//! The tables behind the particle effect panel: the randomised parameters with
//! their drag speed and curve range, the enumeration labels, the sections and
//! which of them a field effect hides, and the rules of the compound rows.

use voxel_document::{
    Billboard, Blend, CollisionMode, EmissionShape, FieldCover, Layer, Parameter, ParticleEffect,
    Shading, Sprite, SubEmitterMode,
};

use super::edit::CurveRange;

/// The randomised parameters in the order of the effect's parameter array.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ParameterId {
    /// The speed at birth.
    InitialVelocity,
    /// The spin speed.
    AngularVelocity,
    /// The speed around the emitter.
    OrbitVelocity,
    /// The speed away from the emitter.
    RadialVelocity,
    /// The acceleration along the velocity.
    LinearAcceleration,
    /// The acceleration away from the emitter.
    RadialAcceleration,
    /// The acceleration around the emitter.
    TangentialAcceleration,
    /// The velocity damping.
    Damping,
    /// The sprite angle.
    Angle,
    /// The sprite scale.
    Scale,
    /// The hue rotation.
    HueVariation,
    /// The turbulence influence.
    TurbulenceInfluence,
}

impl ParameterId {
    /// The index of the parameter in the effect's parameter array.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// The access to a parameter of an effect by identifier.
pub fn parameter_mut(effect: &mut ParticleEffect, id: ParameterId) -> &mut Parameter {
    &mut effect.parameters[id.index()]
}

/// The row of a randomised parameter in the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParameterRow {
    /// The row label.
    pub label: &'static str,
    /// The parameter edited.
    pub id: ParameterId,
    /// The change per dragged pixel.
    pub speed: f32,
    /// The value range of the curve editor.
    pub range: CurveRange,
}

/// Builds a parameter row.
const fn row(
    label: &'static str,
    id: ParameterId,
    speed: f32,
    low: f32,
    high: f32,
) -> ParameterRow {
    ParameterRow {
        label,
        id,
        speed,
        range: CurveRange { low, high },
    }
}

/// Every parameter row of the panel, in the order the sections list them.
pub const PARAMETER_ROWS: [ParameterRow; 12] = [
    row(
        "Initial velocity",
        ParameterId::InitialVelocity,
        0.01,
        0.0,
        2.0,
    ),
    row(
        "Angular velocity",
        ParameterId::AngularVelocity,
        1.0,
        -1.0,
        1.0,
    ),
    row(
        "Orbit velocity",
        ParameterId::OrbitVelocity,
        0.01,
        -1.0,
        1.0,
    ),
    row(
        "Radial velocity",
        ParameterId::RadialVelocity,
        0.01,
        -1.0,
        1.0,
    ),
    row("Linear", ParameterId::LinearAcceleration, 0.05, -1.0, 1.0),
    row("Radial", ParameterId::RadialAcceleration, 0.05, -1.0, 1.0),
    row(
        "Tangential",
        ParameterId::TangentialAcceleration,
        0.05,
        -1.0,
        1.0,
    ),
    row("Damping", ParameterId::Damping, 0.05, 0.0, 2.0),
    row("Angle", ParameterId::Angle, 1.0, -1.0, 1.0),
    row("Scale", ParameterId::Scale, 0.01, 0.0, 3.0),
    row("Hue variation", ParameterId::HueVariation, 0.01, -1.0, 1.0),
    row(
        "Influence",
        ParameterId::TurbulenceInfluence,
        0.01,
        0.0,
        1.0,
    ),
];

/// The row of a parameter.
pub fn parameter_row(id: ParameterId) -> &'static ParameterRow {
    &PARAMETER_ROWS[id.index()]
}

/// Edits one end of a parameter's range, keeping the pair ordered: a changed
/// minimum pushes the maximum up, a changed maximum pulls the minimum down.
/// Returns whether anything changed.
pub fn edit_parameter_range(parameter: &mut Parameter, values: [f32; 2]) -> bool {
    if values[0] != parameter.minimum {
        parameter.minimum = values[0];
        parameter.maximum = parameter.maximum.max(values[0]);
        true
    } else if values[1] != parameter.maximum {
        parameter.maximum = values[1];
        parameter.minimum = parameter.minimum.min(values[1]);
        true
    } else {
        false
    }
}

/// Clamps an integer amount into a range.
pub fn clamp_amount(value: i64, low: i64, high: i64) -> u32 {
    u32::try_from(value.clamp(low, high)).unwrap_or(0)
}

/// The labels of the emission shapes, in enumerator order.
pub const SHAPE_LABELS: [&str; 5] = ["Point", "Sphere", "Sphere surface", "Box", "Ring"];
/// The labels of the collision modes, in enumerator order.
pub const COLLISION_LABELS: [&str; 3] = ["Disabled", "Rigid", "Hide on contact"];
/// The labels of the sub emitter modes, in enumerator order.
pub const SUB_EMITTER_LABELS: [&str; 4] = ["Disabled", "Constant", "At end", "At collision"];
/// The labels of the sprites, in enumerator order.
pub const SPRITE_LABELS: [&str; 6] = ["Soft", "Disc", "Smoke", "Cube", "Streak", "Ring"];
/// The labels of the billboard modes, in enumerator order.
pub const BILLBOARD_LABELS: [&str; 3] = ["Camera", "Velocity", "Horizontal"];
/// The labels of the shading modes, in enumerator order.
pub const SHADING_LABELS: [&str; 4] = ["Unlit", "Lit", "Volumetric", "Analytic"];
/// The labels of the render layers, in enumerator order.
pub const LAYER_LABELS: [&str; 2] = ["Scene", "Sharp"];
/// The labels of the field cover modes, in enumerator order.
pub const COVER_LABELS: [&str; 2] = ["Ignore", "Stop"];
/// The labels of the blend modes, in enumerator order.
pub const BLEND_LABELS: [&str; 2] = ["Alpha", "Additive"];

/// An enumeration shown as a combo box whose values index a label table.
pub trait LabelledEnum: Copy {
    /// The display text of each enumerator, in order.
    fn labels() -> &'static [&'static str];
    /// The index of the value among the labels.
    fn position(self) -> usize;
    /// The value at an index, or `None` when it is out of range.
    fn at(position: usize) -> Option<Self>;
}

/// Implements `LabelledEnum` for an enumeration whose wire codes follow its
/// label order.
macro_rules! labelled {
    ($type:ty, $labels:expr) => {
        impl LabelledEnum for $type {
            /// The display text of each enumerator.
            fn labels() -> &'static [&'static str] {
                &$labels
            }

            /// The enumerator's code.
            fn position(self) -> usize {
                self as usize
            }

            /// The enumerator of a code.
            fn at(position: usize) -> Option<Self> {
                u8::try_from(position).ok().and_then(Self::from_code)
            }
        }
    };
}

labelled!(EmissionShape, SHAPE_LABELS);
labelled!(CollisionMode, COLLISION_LABELS);
labelled!(SubEmitterMode, SUB_EMITTER_LABELS);
labelled!(Sprite, SPRITE_LABELS);
labelled!(Billboard, BILLBOARD_LABELS);
labelled!(Shading, SHADING_LABELS);
labelled!(Layer, LAYER_LABELS);
labelled!(FieldCover, COVER_LABELS);
labelled!(Blend, BLEND_LABELS);

/// Sets an enumeration from a combo selection. Returns whether the value
/// changed.
pub fn select_enum<T: LabelledEnum + PartialEq>(value: &mut T, position: usize) -> bool {
    match T::at(position) {
        Some(next) if next != *value => {
            *value = next;
            true
        }
        _ => false,
    }
}

/// The collapsible sections of the panel, in order.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Section {
    /// The camera-following field of weather particles.
    Field,
    /// Amount, lifetime and timing.
    Time,
    /// The emission shape.
    EmissionShape,
    /// Direction and initial velocity.
    DirectionAndVelocity,
    /// Angular, orbit and radial velocity.
    AnimatedVelocity,
    /// Gravity, wind and accelerations.
    Accelerations,
    /// Colour, scale and angle.
    Display,
    /// Noise forces.
    Turbulence,
    /// Collision response.
    Collision,
    /// Gas pressure.
    Gas,
    /// The effect spawned by particles.
    SubEmitter,
    /// Sprite, shading and blend.
    Draw,
    /// The light each particle casts.
    Light,
}

impl Section {
    /// Every section in the order the panel lists them.
    pub const ALL: [Self; 13] = [
        Self::Field,
        Self::Time,
        Self::EmissionShape,
        Self::DirectionAndVelocity,
        Self::AnimatedVelocity,
        Self::Accelerations,
        Self::Display,
        Self::Turbulence,
        Self::Collision,
        Self::Gas,
        Self::SubEmitter,
        Self::Draw,
        Self::Light,
    ];

    /// The header text.
    pub fn title(self) -> &'static str {
        match self {
            Self::Field => "Field",
            Self::Time => "Time",
            Self::EmissionShape => "Emission shape",
            Self::DirectionAndVelocity => "Direction and velocity",
            Self::AnimatedVelocity => "Animated velocity",
            Self::Accelerations => "Accelerations",
            Self::Display => "Display",
            Self::Turbulence => "Turbulence",
            Self::Collision => "Collision",
            Self::Gas => "Gas",
            Self::SubEmitter => "Sub emitter",
            Self::Draw => "Draw",
            Self::Light => "Light",
        }
    }

    /// Whether the header starts expanded.
    pub fn default_open(self) -> bool {
        matches!(
            self,
            Self::Field
                | Self::Time
                | Self::EmissionShape
                | Self::DirectionAndVelocity
                | Self::Display
                | Self::Draw
        )
    }

    /// Whether the section is shown for an effect: simulation-only sections are
    /// hidden for field effects.
    pub fn visible(self, field_enabled: bool) -> bool {
        match self {
            Self::Field | Self::Display | Self::SubEmitter | Self::Draw => true,
            _ => !field_enabled,
        }
    }

    /// The parameter rows the section holds.
    pub fn parameters(self) -> &'static [ParameterId] {
        match self {
            Self::DirectionAndVelocity => &[ParameterId::InitialVelocity],
            Self::AnimatedVelocity => &[
                ParameterId::AngularVelocity,
                ParameterId::OrbitVelocity,
                ParameterId::RadialVelocity,
            ],
            Self::Accelerations => &[
                ParameterId::LinearAcceleration,
                ParameterId::RadialAcceleration,
                ParameterId::TangentialAcceleration,
                ParameterId::Damping,
            ],
            Self::Display => &[
                ParameterId::Angle,
                ParameterId::Scale,
                ParameterId::HueVariation,
            ],
            Self::Turbulence => &[ParameterId::TurbulenceInfluence],
            _ => &[],
        }
    }
}

/// The sections shown for an effect, in order.
pub fn visible_sections(effect: &ParticleEffect) -> Vec<Section> {
    Section::ALL
        .into_iter()
        .filter(|section| section.visible(effect.field.enabled))
        .collect()
}

/// The emission shape rows that apply to a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmissionRow {
    /// The sphere radius.
    SphereRadius,
    /// The box half extents.
    BoxExtents,
    /// The ring axis.
    RingAxis,
    /// The ring outer radius.
    RingRadius,
    /// The ring inner radius.
    RingInnerRadius,
    /// The ring height.
    RingHeight,
}

/// The shape specific rows listed after the offset.
pub fn emission_rows(shape: EmissionShape) -> &'static [EmissionRow] {
    match shape {
        EmissionShape::Sphere | EmissionShape::SphereSurface => &[EmissionRow::SphereRadius],
        EmissionShape::Box => &[EmissionRow::BoxExtents],
        EmissionShape::Ring => &[
            EmissionRow::RingAxis,
            EmissionRow::RingRadius,
            EmissionRow::RingInnerRadius,
            EmissionRow::RingHeight,
        ],
        EmissionShape::Point => &[],
    }
}

/// The shading dependent rows of the Draw section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRows {
    /// Density, self shadow and cast shadows.
    pub volumetric: bool,
    /// Ambient share, scatter anisotropy and scatter floor.
    pub analytic: bool,
    /// Receive shadows.
    pub receive_shadows: bool,
}

/// Which shading specific rows the Draw section shows.
pub fn draw_rows(shading: Shading) -> DrawRows {
    DrawRows {
        volumetric: shading == Shading::Volumetric,
        analytic: shading == Shading::Analytic,
        receive_shadows: shading != Shading::Analytic && shading != Shading::Unlit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parameter rows follow the effect's array order.
    #[test]
    fn rows_follow_array_order() {
        for (index, row) in PARAMETER_ROWS.iter().enumerate() {
            assert_eq!(row.id.index(), index);
        }
        assert_eq!(parameter_row(ParameterId::Scale).label, "Scale");
        let mut effect = ParticleEffect::default();
        parameter_mut(&mut effect, ParameterId::Damping).maximum = 3.0;
        assert_eq!(effect.parameters[7].maximum, 3.0);
    }

    /// A changed minimum pushes the maximum up and the reverse.
    #[test]
    fn range_stays_ordered() {
        let mut parameter = Parameter {
            minimum: 1.0,
            maximum: 2.0,
            ..Parameter::default()
        };
        assert!(edit_parameter_range(&mut parameter, [3.0, 2.0]));
        assert_eq!((parameter.minimum, parameter.maximum), (3.0, 3.0));
        assert!(edit_parameter_range(&mut parameter, [3.0, 1.0]));
        assert_eq!((parameter.minimum, parameter.maximum), (1.0, 1.0));
        assert!(!edit_parameter_range(&mut parameter, [1.0, 1.0]));
    }

    /// Amounts clamp into their range.
    #[test]
    fn amount_clamps() {
        assert_eq!(clamp_amount(-5, 1, 10), 1);
        assert_eq!(clamp_amount(50, 1, 10), 10);
        assert_eq!(clamp_amount(4, 1, 10), 4);
    }

    /// Labels line up with the enumerators.
    #[test]
    fn enum_labels_match_codes() {
        assert_eq!(
            EmissionShape::labels()[EmissionShape::Ring.position()],
            "Ring"
        );
        assert_eq!(Sprite::labels()[Sprite::Streak.position()], "Streak");
        assert_eq!(Blend::labels()[Blend::Additive.position()], "Additive");
        assert_eq!(Shading::labels().len(), 4);
        let mut mode = CollisionMode::Disabled;
        assert!(select_enum(&mut mode, 2));
        assert_eq!(mode, CollisionMode::HideOnContact);
        assert!(!select_enum(&mut mode, 2));
        assert!(!select_enum(&mut mode, 9));
    }

    /// Field effects hide the simulation only sections.
    #[test]
    fn field_hides_simulation_sections() {
        let mut effect = ParticleEffect::default();
        assert_eq!(visible_sections(&effect).len(), 13);
        effect.field.enabled = true;
        let shown = visible_sections(&effect);
        assert_eq!(
            shown,
            vec![
                Section::Field,
                Section::Display,
                Section::SubEmitter,
                Section::Draw
            ]
        );
        assert!(Section::Time.default_open());
        assert!(!Section::Gas.default_open());
    }

    /// Shape and shading select their rows.
    #[test]
    fn shape_and_shading_rows() {
        assert!(emission_rows(EmissionShape::Point).is_empty());
        assert_eq!(emission_rows(EmissionShape::Ring).len(), 4);
        assert_eq!(
            emission_rows(EmissionShape::SphereSurface),
            &[EmissionRow::SphereRadius]
        );
        assert!(draw_rows(Shading::Volumetric).volumetric);
        assert!(draw_rows(Shading::Volumetric).receive_shadows);
        assert!(!draw_rows(Shading::Analytic).receive_shadows);
        assert!(draw_rows(Shading::Analytic).analytic);
        assert!(!draw_rows(Shading::Unlit).receive_shadows);
    }
}
