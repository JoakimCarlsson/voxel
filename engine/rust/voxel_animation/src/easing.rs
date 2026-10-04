//! Easing curves that shape the time between two keys and the weight of a blend.

use std::f32::consts::PI;

use voxel_math::{clamp, max};

/// The family of an easing curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transition {
    /// No shaping.
    #[default]
    Linear,
    /// A quarter sine wave.
    Sine,
    /// A square.
    Quad,
    /// A cube.
    Cubic,
    /// An exponential.
    Expo,
    /// A circular arc.
    Circ,
    /// A curve that overshoots before settling.
    Back,
}

impl Transition {
    /// Decodes the integer the C++ side stores; unknown values are linear.
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Sine,
            2 => Self::Quad,
            3 => Self::Cubic,
            4 => Self::Expo,
            5 => Self::Circ,
            6 => Self::Back,
            _ => Self::Linear,
        }
    }

    /// The integer the C++ side stores.
    pub fn code(self) -> u32 {
        match self {
            Self::Linear => 0,
            Self::Sine => 1,
            Self::Quad => 2,
            Self::Cubic => 3,
            Self::Expo => 4,
            Self::Circ => 5,
            Self::Back => 6,
        }
    }
}

/// Which end of a curve is eased.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ease {
    /// The start.
    In,
    /// The end.
    Out,
    /// Both ends.
    #[default]
    InOut,
    /// The middle.
    OutIn,
}

impl Ease {
    /// Decodes the integer the C++ side stores; unknown values are in-out.
    pub fn from_code(code: u32) -> Self {
        match code {
            0 => Self::In,
            1 => Self::Out,
            3 => Self::OutIn,
            _ => Self::InOut,
        }
    }

    /// The integer the C++ side stores.
    pub fn code(self) -> u32 {
        match self {
            Self::In => 0,
            Self::Out => 1,
            Self::InOut => 2,
            Self::OutIn => 3,
        }
    }
}

/// A curve family and the end it eases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Easing {
    /// The curve family.
    pub transition: Transition,
    /// The eased end.
    pub ease: Ease,
}

/// The ease-in form of a curve.
fn ease_in(transition: Transition, t: f32) -> f32 {
    match transition {
        Transition::Sine => 1.0 - (t * PI * 0.5).cos(),
        Transition::Quad => t * t,
        Transition::Cubic => t * t * t,
        Transition::Expo => {
            if t <= 0.0 {
                0.0
            } else {
                2.0_f32.powf(10.0 * (t - 1.0))
            }
        }
        Transition::Circ => 1.0 - max(1.0 - (t * t), 0.0).sqrt(),
        Transition::Back => {
            const OVERSHOOT: f32 = 1.70158;
            t * t * (((OVERSHOOT + 1.0) * t) - OVERSHOOT)
        }
        Transition::Linear => t,
    }
}

/// The ease-out form of a curve, the mirror of its ease-in form.
fn ease_out(transition: Transition, t: f32) -> f32 {
    1.0 - ease_in(transition, 1.0 - t)
}

/// Evaluates an easing curve at a progress clamped to `[0, 1]`.
pub fn ease_curve(blend: f32, easing: Easing) -> f32 {
    let t = clamp(blend, 0.0, 1.0);
    if easing.transition == Transition::Linear {
        return t;
    }
    let transition = easing.transition;
    match easing.ease {
        Ease::In => ease_in(transition, t),
        Ease::Out => ease_out(transition, t),
        Ease::InOut => {
            if t < 0.5 {
                ease_in(transition, t * 2.0) * 0.5
            } else {
                0.5 + (ease_out(transition, (t * 2.0) - 1.0) * 0.5)
            }
        }
        Ease::OutIn => {
            if t < 0.5 {
                ease_out(transition, t * 2.0) * 0.5
            } else {
                0.5 + (ease_in(transition, (t * 2.0) - 1.0) * 0.5)
            }
        }
    }
}
