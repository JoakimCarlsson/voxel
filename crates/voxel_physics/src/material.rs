//! Surface and mass properties of a physics shape.
//!
//! [`Material`] is the physics material; [`clamped`] builds one from authored
//! values.

use voxel_math::select_max;

/// Surface and mass properties of a physics shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Density in kilograms per cubic metre.
    pub density: f32,
    /// Coulomb friction coefficient.
    pub friction: f32,
    /// Bounciness between zero and one.
    pub restitution: f32,
    /// Resistance to rolling.
    pub rolling_resistance: f32,
}

impl Default for Material {
    /// Returns density 1000, friction 0.6, and zero restitution and rolling
    /// resistance.
    fn default() -> Self {
        Self {
            density: 1000.0,
            friction: 0.6,
            restitution: 0.0,
            rolling_resistance: 0.0,
        }
    }
}

/// Smallest density a clamped physics material has.
const MIN_DENSITY: f32 = 0.001;

/// Builds a physics material from authored values, clamping density to at
/// least 0.001 and friction, restitution and rolling resistance to at least
/// zero.
pub fn clamped(density: f32, friction: f32, restitution: f32, rolling_resistance: f32) -> Material {
    Material {
        density: select_max(density, MIN_DENSITY),
        friction: select_max(friction, 0.0),
        restitution: select_max(restitution, 0.0),
        rolling_resistance: select_max(rolling_resistance, 0.0),
    }
}
