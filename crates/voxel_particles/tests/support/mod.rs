//! Shared helpers of the particle tests: effects, advancing and box colliders.

#![allow(dead_code, reason = "each test binary uses part of the helpers")]

use voxel_document::ParticleEffect;
use voxel_math::{Aabb, Vec3};
use voxel_particles::{
    ParameterId, ParticleCollider, ParticleContact, ParticleWorld, parameter_mut,
};

/// Sets a parameter's range with a flat curve.
pub fn set_range(effect: &mut ParticleEffect, id: ParameterId, minimum: f32, maximum: f32) {
    let parameter = parameter_mut(effect, id);
    parameter.minimum = minimum;
    parameter.maximum = maximum;
    parameter.curve = voxel_document::Curve::default();
}

/// Ten sparks flying straight up at two metres per second with no gravity.
pub fn make_sparks() -> ParticleEffect {
    let mut effect = ParticleEffect {
        amount: 10,
        lifetime: 1.0,
        gravity: Vec3::ZERO,
        spread_degrees: 0.0,
        ..ParticleEffect::default()
    };
    set_range(&mut effect, ParameterId::InitialVelocity, 2.0, 2.0);
    effect
}

/// Advances a world in sixty hertz frames and returns the live count.
pub fn advance_for(
    world: &mut ParticleWorld,
    seconds: f32,
    collider: Option<&dyn ParticleCollider>,
) -> u32 {
    let frames = (seconds * 60.0).round() as i64;
    for _ in 0..frames {
        world.advance(1.0 / 60.0, collider, &[]);
    }
    world.stats().alive
}

/// Whether two floats differ by at most `tolerance`.
pub fn close(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

/// Whether two vectors differ by at most `tolerance` per component.
pub fn close3(a: Vec3, b: Vec3, tolerance: f32) -> bool {
    close(a.x, b.x, tolerance) && close(a.y, b.y, tolerance) && close(a.z, b.z, tolerance)
}

/// A collider of solid axis aligned boxes, swept with the slab method.
#[derive(Default)]
pub struct BoxCollider {
    /// The solid boxes.
    pub boxes: Vec<Aabb>,
}

/// The component of a vector along an axis.
fn component(value: Vec3, axis: usize) -> f32 {
    [value.x, value.y, value.z][axis]
}

impl BoxCollider {
    /// Sweeps one box and returns the entry time and normal when the path
    /// enters it from outside.
    fn enter(solid: &Aabb, from: Vec3, to: Vec3) -> Option<(f32, Vec3)> {
        let delta = to - from;
        let mut t_enter = f32::NEG_INFINITY;
        let mut t_exit = 1.0_f32;
        let mut normal = Vec3::ZERO;
        for axis in 0..3 {
            let start = component(from, axis);
            let travel = component(delta, axis);
            let low = component(solid.min, axis);
            let high = component(solid.max, axis);
            if travel.abs() < 1e-9 {
                if start < low || start > high {
                    return None;
                }
                continue;
            }
            let mut near = (low - start) / travel;
            let mut far = (high - start) / travel;
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            if near > t_enter {
                t_enter = near;
                let mut axis_normal = [0.0_f32; 3];
                axis_normal[axis] = if travel > 0.0 { -1.0 } else { 1.0 };
                normal = Vec3::from_array(axis_normal);
            }
            t_exit = t_exit.min(far);
        }
        (t_enter > 0.0 && t_enter <= t_exit).then_some((t_enter, normal))
    }
}

impl ParticleCollider for BoxCollider {
    /// Returns the earliest entry among the boxes.
    fn sweep(&self, from: Vec3, to: Vec3) -> Option<ParticleContact> {
        self.boxes
            .iter()
            .filter_map(|solid| Self::enter(solid, from, to))
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(time, normal)| ParticleContact {
                position: from.lerp(to, time),
                normal,
            })
    }
}
