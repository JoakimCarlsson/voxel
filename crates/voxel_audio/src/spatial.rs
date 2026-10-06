//! Distance attenuation, directional cones, Doppler and stereo panning of a
//! positioned source heard by a listener.

use std::f32::consts::PI;

use voxel_math::{Vec3, clamp, max};

/// Speed of sound in metres per second used for Doppler.
const SPEED_OF_SOUND: f32 = 343.0;

/// How a source's loudness falls with distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rolloff {
    /// Falls as the inverse of distance.
    InverseDistance,
    /// Falls linearly to silence at the maximum distance.
    Linear,
    /// Does not fall.
    None,
}

/// The minimum and maximum distance and the rolloff between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attenuation {
    /// The rolloff curve.
    pub rolloff: Rolloff,
    /// The distance inside which the source is at full gain.
    pub minimum_distance: f32,
    /// The distance at which the rolloff ends.
    pub maximum_distance: f32,
}

impl Default for Attenuation {
    /// Inverse distance rolloff between one and a hundred metres.
    fn default() -> Self {
        Self {
            rolloff: Rolloff::InverseDistance,
            minimum_distance: 1.0,
            maximum_distance: 100.0,
        }
    }
}

/// The directional cone of a source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// The full angle inside which the source is at full gain, in degrees.
    pub inner_degrees: f32,
    /// The full angle outside which the source is at its outer gain, in degrees.
    pub outer_degrees: f32,
    /// The gain outside the outer angle.
    pub outer_gain: f32,
}

impl Default for Cone {
    /// A cone that does not narrow the sound.
    fn default() -> Self {
        Self {
            inner_degrees: 360.0,
            outer_degrees: 360.0,
            outer_gain: 0.0,
        }
    }
}

impl Cone {
    /// Reports whether the cone narrows the sound: the outer angle is under 360.
    fn directional(&self) -> bool {
        self.outer_degrees < 360.0
    }
}

/// Listener, source and shaping state that [`spatialize`] reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialInput {
    /// The listener position.
    pub listener_position: Vec3,
    /// The direction the listener faces.
    pub listener_forward: Vec3,
    /// The listener's right-hand direction.
    pub listener_right: Vec3,
    /// The listener velocity.
    pub listener_velocity: Vec3,
    /// The source position.
    pub source_position: Vec3,
    /// The direction the source faces.
    pub source_forward: Vec3,
    /// The source velocity.
    pub source_velocity: Vec3,
    /// The distance model.
    pub attenuation: Attenuation,
    /// The directional cone.
    pub cone: Cone,
    /// Whether Doppler shifts the rate.
    pub doppler: bool,
    /// The Doppler exaggeration, clamped to `[0, 10]`.
    pub doppler_scale: f32,
}

/// Per-channel and overall gain, playback rate and distance from [`spatialize`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialResult {
    /// The gain of the left channel.
    pub gain_left: f32,
    /// The gain of the right channel.
    pub gain_right: f32,
    /// The gain before panning.
    pub gain: f32,
    /// The playback rate ratio.
    pub rate: f32,
    /// The source to listener distance.
    pub distance: f32,
}

/// The unit vector of `value`, or `None` when its length is near zero.
fn unit(value: Vec3) -> Option<Vec3> {
    let size = value.length();
    if size <= 1e-6 {
        None
    } else {
        Some(value / size)
    }
}

/// Converts radians to degrees.
fn degrees(radians: f32) -> f32 {
    radians * (180.0 / PI)
}

/// Gain from distance under an attenuation model, in `[0, 1]`; 1 inside the
/// minimum distance.
pub fn distance_attenuation(attenuation: &Attenuation, distance: f32) -> f32 {
    let minimum = max(attenuation.minimum_distance, 0.001);
    let maximum = max(attenuation.maximum_distance, minimum);
    if distance <= minimum {
        return 1.0;
    }
    if distance >= maximum {
        return if attenuation.rolloff == Rolloff::None {
            1.0
        } else {
            0.0
        };
    }
    match attenuation.rolloff {
        Rolloff::None => 1.0,
        Rolloff::Linear => clamp((maximum - distance) / (maximum - minimum), 0.0, 1.0),
        Rolloff::InverseDistance => {
            let inverse = minimum / distance;
            let edge = minimum / maximum;
            clamp((inverse - edge) / (1.0 - edge), 0.0, 1.0)
        }
    }
}

/// Gain from the source's directional cone: 1 for a non-directional cone, else
/// a gain between 1 and the outer gain. `source_forward` is the source's
/// facing and `to_listener` the direction from the source to the listener.
pub fn cone_attenuation(cone: &Cone, source_forward: Vec3, to_listener: Vec3) -> f32 {
    if !cone.directional() {
        return 1.0;
    }
    let forward = unit(source_forward).unwrap_or(Vec3::new(0.0, 0.0, -1.0));
    let direction = unit(to_listener).unwrap_or(forward);
    let cosine = clamp(forward.dot(direction), -1.0, 1.0);
    let angle = degrees(cosine.acos()) * 2.0;
    let inner = clamp(cone.inner_degrees, 0.0, 360.0);
    let outer = clamp(cone.outer_degrees, inner, 360.0);
    if angle <= inner {
        return 1.0;
    }
    let outer_gain = clamp(cone.outer_gain, 0.0, 1.0);
    if angle >= outer {
        return outer_gain;
    }
    let blend = (angle - inner) / max(outer - inner, 1e-4);
    1.0 + ((outer_gain - 1.0) * blend)
}

/// Playback rate ratio from listener and source motion, clamped to
/// `[0.25, 4]`; 1 when Doppler is off or the distance is negligible.
pub fn doppler_rate(input: &SpatialInput, distance: f32) -> f32 {
    if !input.doppler || distance <= 1e-4 {
        return 1.0;
    }
    let direction = (input.source_position - input.listener_position) / distance;
    let scale = clamp(input.doppler_scale, 0.0, 10.0);
    let listener = input.listener_velocity.dot(direction) * scale;
    let source = input.source_velocity.dot(direction) * scale;
    let numerator = SPEED_OF_SOUND + listener;
    let denominator = SPEED_OF_SOUND + source;
    if denominator <= 1.0 || numerator <= 0.0 {
        return 1.0;
    }
    clamp(numerator / denominator, 0.25, 4.0)
}

/// Combines attenuation, cone, Doppler and stereo panning.
pub fn spatialize(input: &SpatialInput) -> SpatialResult {
    let offset = input.source_position - input.listener_position;
    let distance = offset.length();
    let attenuation = distance_attenuation(&input.attenuation, distance);
    let cone = cone_attenuation(&input.cone, input.source_forward, -offset);
    let gain = attenuation * cone;
    let rate = doppler_rate(input, distance);

    let right = unit(input.listener_right).unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let direction = unit(offset).unwrap_or_default();
    let lateral = if distance <= 1e-4 {
        0.0
    } else {
        clamp(direction.dot(right), -1.0, 1.0)
    };
    let forward = unit(input.listener_forward).unwrap_or(Vec3::new(0.0, 0.0, -1.0));
    let behind = clamp(direction.dot(forward), -1.0, 1.0);
    let rear = if behind < 0.0 {
        1.0 + (behind * 0.25)
    } else {
        1.0
    };

    let pan = (lateral + 1.0) * 0.5;
    let angle = pan * (PI * 0.5);
    SpatialResult {
        gain_left: angle.cos() * gain * rear,
        gain_right: angle.sin() * gain * rear,
        gain,
        rate,
        distance,
    }
}
