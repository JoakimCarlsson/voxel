//! Sampling of the curves, gradients and parameters of an authored effect.

use voxel_document::{
    Color, Curve, CurveInterpolation, Field, FieldCover, Gradient, PARAMETER_COUNT, PARAMETER_KEYS,
    Parameter, ParticleColor, ParticleEffect,
};

/// The most particles an effect may emit at once.
pub const MAX_AMOUNT: u32 = 65_536;
/// The most particles a field holds.
pub const FIELD_MAX_COUNT: u32 = 262_144;
/// The number of samples a field colour ramp is baked to.
pub const FIELD_RAMP_SAMPLES: usize = 16;
/// The number of impact samples a field tracks.
pub const IMPACT_SAMPLES: usize = 8;
/// The most impact candidates a field evaluates.
pub const IMPACT_MAX_COUNT: u32 = 65_536;

/// Identifies a randomised, curve shaped particle parameter; the value is its
/// index in [`ParticleEffect::parameters`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ParameterId {
    /// Launch speed.
    InitialVelocity,
    /// Spin in degrees per second.
    AngularVelocity,
    /// Turns per second around the emitter axis.
    OrbitVelocity,
    /// Speed away from the origin.
    RadialVelocity,
    /// Acceleration along the heading.
    LinearAcceleration,
    /// Acceleration away from the origin.
    RadialAcceleration,
    /// Acceleration around the emitter axis.
    TangentialAcceleration,
    /// Speed lost per second.
    Damping,
    /// Rotation in degrees.
    Angle,
    /// Size multiplier.
    Scale,
    /// Hue rotation in turns.
    HueVariation,
    /// How strongly turbulence steers.
    TurbulenceInfluence,
}

impl ParameterId {
    /// Every parameter in index order.
    pub const ALL: [Self; PARAMETER_COUNT] = [
        Self::InitialVelocity,
        Self::AngularVelocity,
        Self::OrbitVelocity,
        Self::RadialVelocity,
        Self::LinearAcceleration,
        Self::RadialAcceleration,
        Self::TangentialAcceleration,
        Self::Damping,
        Self::Angle,
        Self::Scale,
        Self::HueVariation,
        Self::TurbulenceInfluence,
    ];

    /// The index of the parameter in an effect's parameter array.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The file key of the parameter.
    pub const fn key(self) -> &'static str {
        PARAMETER_KEYS[self as usize]
    }

    /// The display label of the parameter.
    pub const fn label(self) -> &'static str {
        match self {
            Self::InitialVelocity => "Initial velocity",
            Self::AngularVelocity => "Angular velocity",
            Self::OrbitVelocity => "Orbit velocity",
            Self::RadialVelocity => "Radial velocity",
            Self::LinearAcceleration => "Linear acceleration",
            Self::RadialAcceleration => "Radial acceleration",
            Self::TangentialAcceleration => "Tangential acceleration",
            Self::Damping => "Damping",
            Self::Angle => "Angle",
            Self::Scale => "Scale",
            Self::HueVariation => "Hue variation",
            Self::TurbulenceInfluence => "Turbulence influence",
        }
    }

    /// The parameter a file key names.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.key() == key)
    }
}

/// Returns the parameter of an effect with the given id.
pub fn parameter(effect: &ParticleEffect, id: ParameterId) -> &Parameter {
    &effect.parameters[id.index()]
}

/// Returns the parameter of an effect with the given id, mutably.
pub fn parameter_mut(effect: &mut ParticleEffect, id: ParameterId) -> &mut Parameter {
    &mut effect.parameters[id.index()]
}

/// Smooths a blend position with a smoothstep.
fn smooth_blend(blend: f32) -> f32 {
    blend * blend * (3.0 - (2.0 * blend))
}

/// Samples a curve, clamping outside its range; an empty curve gives 1.
pub fn sample_curve(curve: &Curve, offset: f32) -> f32 {
    let points = &curve.points;
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 1.0;
    };
    if offset <= first.offset {
        return first.value;
    }
    if offset >= last.offset {
        return last.value;
    }
    let mut upper = 1;
    while upper < points.len() && points[upper].offset < offset {
        upper += 1;
    }
    let from = points[upper - 1];
    let to = points[upper];
    let span = to.offset - from.offset;
    let mut blend = if span > 0.0 {
        (offset - from.offset) / span
    } else {
        1.0
    };
    if curve.interpolation == CurveInterpolation::Smooth {
        blend = smooth_blend(blend);
    }
    from.value + ((to.value - from.value) * blend)
}

/// The colour a gradient gives when it has no stops: white and opaque.
pub fn default_particle_color() -> ParticleColor {
    ParticleColor {
        color: Color::default(),
        alpha: 1.0,
    }
}

/// Samples a gradient, clamping outside its range; an empty gradient gives
/// opaque white.
pub fn sample_gradient(gradient: &Gradient, offset: f32) -> ParticleColor {
    let stops = &gradient.stops;
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return default_particle_color();
    };
    if offset <= first.offset {
        return first.value;
    }
    if offset >= last.offset {
        return last.value;
    }
    let mut upper = 1;
    while upper < stops.len() && stops[upper].offset < offset {
        upper += 1;
    }
    let from = stops[upper - 1];
    let to = stops[upper];
    let span = to.offset - from.offset;
    let blend = if span > 0.0 {
        (offset - from.offset) / span
    } else {
        1.0
    };
    let mix = |a: f32, b: f32| a + ((b - a) * blend);
    ParticleColor {
        color: Color::new(
            mix(from.value.color.r, to.value.color.r),
            mix(from.value.color.g, to.value.color.g),
            mix(from.value.color.b, to.value.color.b),
        ),
        alpha: mix(from.value.alpha, to.value.alpha),
    }
}

/// Orders a curve's points by offset, keeping the order of equal offsets.
pub fn sort_curve(curve: &mut Curve) {
    curve.points.sort_by(|left, right| {
        left.offset
            .partial_cmp(&right.offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Orders a gradient's stops by offset, keeping the order of equal offsets.
pub fn sort_gradient(gradient: &mut Gradient) {
    gradient.stops.sort_by(|left, right| {
        left.offset
            .partial_cmp(&right.offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Whether a value is greater than zero; false for NaN.
pub(crate) fn is_positive(value: f32) -> bool {
    value > 0.0
}

/// The volume of a field's extents in cubic metres.
pub fn field_volume(field: &Field) -> f32 {
    field.extents.x * field.extents.y * field.extents.z
}

/// The number of particles a field holds at a fraction of its full density,
/// capped at [`FIELD_MAX_COUNT`]; zero if the field is disabled.
pub fn field_count(field: &Field, amount_ratio: f32) -> u32 {
    if !field.enabled || !is_positive(amount_ratio) || !is_positive(field.density) {
        return 0;
    }
    let wanted = (field.density * field_volume(field) * voxel_math::min(amount_ratio, 1.0)).ceil();
    voxel_math::min(wanted, FIELD_MAX_COUNT as f32) as u32
}

/// The number of impact candidates to evaluate for `drops` field particles:
/// zero unless the field stops at cover and has an impact ratio.
pub fn impact_count(field: &Field, drops: u32) -> u32 {
    if field.cover != FieldCover::Stop || !is_positive(field.impact_ratio) || drops == 0 {
        return 0;
    }
    let wanted = (drops as f32 * field.impact_ratio).ceil();
    voxel_math::min(wanted, IMPACT_MAX_COUNT as f32) as u32
}
