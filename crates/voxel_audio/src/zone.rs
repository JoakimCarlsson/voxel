//! Audio zones: how strongly a position is inside a box, and the blend of two
//! environments.

use voxel_math::{Transform, Vec3, clamp, max, min};

/// The reverb and filtering a zone applies to what is heard inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    /// The reverb send level.
    pub reverb_send: f32,
    /// The reverb decay time in seconds.
    pub reverb_decay_seconds: f32,
    /// The reverb damping.
    pub reverb_damping: f32,
    /// The high-frequency damping.
    pub high_frequency_damping: f32,
    /// The gain of ambience.
    pub ambient_gain: f32,
}

impl Default for Environment {
    /// A moderate reverb that is not sent to, no damping and full ambience.
    fn default() -> Self {
        Self {
            reverb_send: 0.0,
            reverb_decay_seconds: 1.2,
            reverb_damping: 0.5,
            high_frequency_damping: 0.0,
            ambient_gain: 1.0,
        }
    }
}

/// Linearly interpolates between two environments; `weight` is clamped to
/// `[0, 1]`.
pub fn blend(from: &Environment, to: &Environment, weight: f32) -> Environment {
    let t = clamp(weight, 0.0, 1.0);
    let lerp = |a: f32, b: f32| a + ((b - a) * t);
    Environment {
        reverb_send: lerp(from.reverb_send, to.reverb_send),
        reverb_decay_seconds: lerp(from.reverb_decay_seconds, to.reverb_decay_seconds),
        reverb_damping: lerp(from.reverb_damping, to.reverb_damping),
        high_frequency_damping: lerp(from.high_frequency_damping, to.high_frequency_damping),
        ambient_gain: lerp(from.ambient_gain, to.ambient_gain),
    }
}

/// A box a position can be inside of, with a soft edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneVolume {
    /// Whether the zone has any effect.
    pub enabled: bool,
    /// The box's pose; the basis axes' lengths are divided out.
    pub transform: Transform,
    /// The half size of the box along each local axis.
    pub half_extents: Vec3,
    /// The width of the soft edge in metres.
    pub transition_distance: f32,
}

/// The length of a basis axis, used to undo its scale; 1 when it is near zero.
fn axis_extent(axis: Vec3) -> f32 {
    let size = axis.length();
    if size <= 1e-6 { 1.0 } else { size }
}

impl ZoneVolume {
    /// How strongly `position` is inside the zone: 1 well inside, 0 well
    /// outside, 0.5 on the surface.
    pub fn weight_at(&self, position: Vec3) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let offset = position - self.transform.origin;
        let basis = &self.transform.basis;
        let local = Vec3::new(
            offset.dot(basis.x) / axis_extent(basis.x),
            offset.dot(basis.y) / axis_extent(basis.y),
            offset.dot(basis.z) / axis_extent(basis.z),
        );
        let half = self.half_extents;
        let delta = Vec3::new(
            local.x.abs() - half.x,
            local.y.abs() - half.y,
            local.z.abs() - half.z,
        );
        let outside = Vec3::new(max(delta.x, 0.0), max(delta.y, 0.0), max(delta.z, 0.0));
        let exterior = outside.length();
        let interior = min(max(delta.x, max(delta.y, delta.z)), 0.0);
        let signed_distance = exterior + interior;
        let span = self.transition_distance * 2.0;
        clamp(0.5 - (signed_distance / span), 0.0, 1.0)
    }
}
