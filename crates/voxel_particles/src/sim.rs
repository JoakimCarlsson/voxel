//! Spawning and integrating single particles.

use voxel_document::{
    CollisionMode, Color, Emission, EmissionShape, ParticleColor, ParticleEffect,
};
use voxel_math::{Basis, Transform, Vec3, clamp, max};

use crate::effect::{ParameterId, parameter, sample_curve, sample_gradient};
use crate::particle::{Particle, ParticleCollider};
use crate::random::{curl_noise, mix_float, unit_random};

/// Two pi in single precision, as the engine computes it.
pub(crate) const TWO_PI: f32 = 2.0 * std::f32::consts::PI;
/// The shortest lifetime a particle is given.
const MINIMUM_LIFETIME: f32 = 1e-4;
/// How far from a surface a colliding particle comes to rest.
const CONTACT_OFFSET: f32 = 1e-3;
/// The speed into a surface above which a hit counts as a collision.
const IMPACT_SPEED: f32 = 0.05;
/// The frame rate the turbulence blend is expressed at.
const TURBULENCE_REFERENCE_RATE: f32 = 60.0;
/// How fast wind pulls a particle along.
const WIND_RESPONSE: f32 = 2.0;

/// The salt of the lifetime stream.
const SALT_LIFETIME: u32 = 1;
/// The salt of the amount ratio cull.
const SALT_RATIO: u32 = 2;
/// The salt of the initial colour ramp lookup.
const SALT_INITIAL_RAMP: u32 = 3;
/// The salt of the emission phase.
pub(crate) const SALT_PHASE: u32 = 4;
/// The first salt of the emission shape.
const SALT_SHAPE_A: u32 = 5;
/// The second salt of the emission shape.
const SALT_SHAPE_B: u32 = 6;
/// The third salt of the emission shape.
const SALT_SHAPE_C: u32 = 7;
/// The first salt of the launch direction.
const SALT_DIRECTION_A: u32 = 8;
/// The second salt of the launch direction.
const SALT_DIRECTION_B: u32 = 9;
/// The salt of the turbulence speed.
const SALT_TURBULENCE_SPEED: u32 = 10;
/// The first salt of the per parameter streams.
const SALT_PARAMETER_BASE: u32 = 32;

/// World up, +y.
const WORLD_UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// Converts degrees to radians the way the engine does.
pub(crate) fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

/// Everything needed to spawn or advance the particles of one effect for one
/// step.
#[derive(Clone, Copy)]
pub(crate) struct StepContext<'a> {
    /// The effect being simulated.
    pub effect: &'a ParticleEffect,
    /// The scene collision, if any.
    pub collider: Option<&'a dyn ParticleCollider>,
    /// Where particles are born.
    pub emission: Transform,
    /// The emitter pose, used by local effects.
    pub to_world: Transform,
    /// The emitter velocity.
    pub emitter_velocity: Vec3,
    /// Seconds the emitter has run.
    pub time: f32,
    /// The share of particles that are kept.
    pub amount_ratio: f32,
    /// Whether particles live in the emitter's space.
    pub local: bool,
    /// The scale of the emitter's basis for local effects.
    pub size_scale: f32,
    /// The wind in the particles' space.
    pub wind: Vec3,
    /// The emitter tint.
    pub tint: Color,
}

impl<'a> StepContext<'a> {
    /// A context for particles born at a world point, with no emitter motion.
    pub(crate) fn at_point(
        effect: &'a ParticleEffect,
        collider: Option<&'a dyn ParticleCollider>,
        origin: Vec3,
        time: f32,
    ) -> Self {
        Self {
            effect,
            collider,
            emission: Transform::new(Basis::IDENTITY, origin),
            to_world: Transform::IDENTITY,
            emitter_velocity: Vec3::ZERO,
            time,
            amount_ratio: 1.0,
            local: false,
            size_scale: 1.0,
            wind: Vec3::ZERO,
            tint: Color::default(),
        }
    }

    /// Converts an emitter local point to world space when the effect
    /// simulates locally, otherwise returns it unchanged.
    pub(crate) fn world_point(&self, point: Vec3) -> Vec3 {
        if self.local {
            self.to_world.transform_point(point)
        } else {
            point
        }
    }

    /// Rotates an emitter local vector to world space when the effect
    /// simulates locally, otherwise returns it unchanged.
    pub(crate) fn world_vector(&self, vector: Vec3) -> Vec3 {
        if self.local {
            self.to_world.basis * vector
        } else {
            vector
        }
    }
}

/// The result of integrating one particle: death, collision and the world
/// position and velocity involved.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Outcome {
    /// Whether the particle died.
    pub died: bool,
    /// Whether it hit something hard enough to count.
    pub collided: bool,
    /// Where it died or hit.
    pub position: Vec3,
    /// Its world velocity there.
    pub velocity: Vec3,
}

/// Normalises `value`, or returns `fallback` when it is nearly zero.
pub(crate) fn safe_normalize(value: Vec3, fallback: Vec3) -> Vec3 {
    let size = value.length();
    if size > 1e-6 { value / size } else { fallback }
}

/// Picks the seeded random value between a parameter's minimum and maximum.
fn parameter_random(effect: &ParticleEffect, id: ParameterId, seed: u32) -> f32 {
    let parameter = parameter(effect, id);
    mix_float(
        parameter.minimum,
        parameter.maximum,
        unit_random(seed, SALT_PARAMETER_BASE + id as u32),
    )
}

/// Returns an effect parameter for a particle at life `offset`: its seeded
/// random value scaled by the parameter curve.
fn parameter_value(effect: &ParticleEffect, id: ParameterId, seed: u32, offset: f32) -> f32 {
    parameter_random(effect, id, seed) * sample_curve(&parameter(effect, id).curve, offset)
}

/// Returns a seeded point inside or on the emission shape, in emitter space.
fn shape_point(emission: &Emission, seed: u32) -> Vec3 {
    let a = unit_random(seed, SALT_SHAPE_A);
    let b = unit_random(seed, SALT_SHAPE_B);
    let c = unit_random(seed, SALT_SHAPE_C);
    match emission.shape {
        EmissionShape::Sphere | EmissionShape::SphereSurface => {
            let z = (a * 2.0) - 1.0;
            let angle = b * TWO_PI;
            let ring = max(1.0 - (z * z), 0.0).sqrt();
            let unit = Vec3::new(ring * angle.cos(), ring * angle.sin(), z);
            let radius = if emission.shape == EmissionShape::Sphere {
                emission.sphere_radius * c.cbrt()
            } else {
                emission.sphere_radius
            };
            unit * radius
        }
        EmissionShape::Box => Vec3::new(
            ((a * 2.0) - 1.0) * emission.box_extents.x,
            ((b * 2.0) - 1.0) * emission.box_extents.y,
            ((c * 2.0) - 1.0) * emission.box_extents.z,
        ),
        EmissionShape::Ring => {
            let axis = safe_normalize(emission.ring_axis, WORLD_UP);
            let helper = if axis.x.abs() > 0.9 {
                Vec3::new(0.0, 1.0, 0.0)
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            let tangent = helper.cross(axis).normalize();
            let bitangent = axis.cross(tangent);
            let inner = clamp(
                emission.ring_inner_radius / max(emission.ring_radius, 1e-6),
                0.0,
                1.0,
            );
            let radius = emission.ring_radius * mix_float(inner * inner, 1.0, a).sqrt();
            let angle = b * TWO_PI;
            let height = (c - 0.5) * emission.ring_height;
            (tangent * (angle.cos() * radius))
                + (bitangent * (angle.sin() * radius))
                + (axis * height)
        }
        EmissionShape::Point => Vec3::ZERO,
    }
}

/// Returns a seeded unit launch direction within the effect's spread cone
/// around its direction.
fn spread_direction(effect: &ParticleEffect, seed: u32) -> Vec3 {
    let spread = radians(effect.spread_degrees);
    let first = ((unit_random(seed, SALT_DIRECTION_A) * 2.0) - 1.0) * spread;
    let second =
        ((unit_random(seed, SALT_DIRECTION_B) * 2.0) - 1.0) * spread * (1.0 - effect.flatness);
    let across = Vec3::new(first.sin(), 0.0, first.cos());
    let mut up = Vec3::new(0.0, second.sin(), second.cos());
    up.z /= max(0.0001, up.z.abs().sqrt());
    let local = Vec3::new(across.x * up.z, up.y, across.z * up.z);
    let forward = safe_normalize(effect.direction, WORLD_UP);
    let mut binormal = WORLD_UP.cross(forward);
    binormal = if binormal.length() < 0.0001 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        binormal.normalize()
    };
    let normal = binormal.cross(forward);
    safe_normalize(
        (binormal * local.x) + (normal * local.y) + (forward * local.z),
        forward,
    )
}

/// Rotates the hue of `color` by `turns` of a full circle.
fn rotate_hue(color: Color, turns: f32) -> Color {
    if turns == 0.0 {
        return color;
    }
    let angle = turns * TWO_PI;
    let cosine = angle.cos();
    let sine = angle.sin();
    let third = 1.0 / 3.0;
    let root = f32::sqrt(third);
    let shared = (1.0 - cosine) * third;
    let a = cosine + shared;
    let b = shared - (root * sine);
    let c = shared + (root * sine);
    Color::new(
        (color.r * a) + (color.g * b) + (color.b * c),
        (color.r * c) + (color.g * a) + (color.b * b),
        (color.r * b) + (color.g * c) + (color.b * a),
    )
}

/// Returns the mean of the basis scale along its three axes.
pub(crate) fn uniform_scale(basis: &Basis) -> f32 {
    let scale = Vec3::new(basis.x.length(), basis.y.length(), basis.z.length());
    let scale = if basis.determinant() < 0.0 {
        Vec3::new(-scale.x, scale.y, scale.z)
    } else {
        scale
    };
    (scale.x + scale.y + scale.z) / 3.0
}

/// Returns `basis` with each axis normalised, removing scale.
pub(crate) fn rotation_of(basis: &Basis) -> Basis {
    Basis::new(
        safe_normalize(basis.x, Vec3::new(1.0, 0.0, 0.0)),
        safe_normalize(basis.y, Vec3::new(0.0, 1.0, 0.0)),
        safe_normalize(basis.z, Vec3::new(0.0, 0.0, 1.0)),
    )
}

/// Multiplies two colours channel by channel.
fn modulate(left: Color, right: Color) -> Color {
    Color::new(left.r * right.r, left.g * right.g, left.b * right.b)
}

/// Updates a particle's colour, size and angle from its age, ramps, curves and
/// tint.
pub(crate) fn apply_display(particle: &mut Particle, context: &StepContext<'_>) {
    let effect = context.effect;
    let offset = clamp(particle.age / particle.lifetime, 0.0, 1.0);
    let seed = particle.seed;
    let mut color = ParticleColor {
        color: effect.color,
        alpha: 1.0,
    };
    if !effect.color_initial_ramp.stops.is_empty() {
        let initial = sample_gradient(
            &effect.color_initial_ramp,
            unit_random(seed, SALT_INITIAL_RAMP),
        );
        color.color = modulate(color.color, initial.color);
        color.alpha *= initial.alpha;
    }
    if !effect.color_ramp.stops.is_empty() {
        let ramp = sample_gradient(&effect.color_ramp, offset);
        color.color = modulate(color.color, ramp.color);
        color.alpha *= ramp.alpha;
    }
    color.alpha *= sample_curve(&effect.alpha_curve, offset);
    color.alpha = clamp(color.alpha, 0.0, 1.0);
    color.color = rotate_hue(
        color.color,
        parameter_value(effect, ParameterId::HueVariation, seed, offset),
    );
    color.color = modulate(color.color, particle.tint);
    particle.color = color;
    particle.size = effect.draw.size
        * max(
            parameter_value(effect, ParameterId::Scale, seed, offset),
            0.0,
        );
    particle.angle =
        radians(parameter_value(effect, ParameterId::Angle, seed, offset)) + particle.spin;
}

/// Initialises `particle` from `seed` at the emission transform. Returns false
/// when the amount ratio culls the particle.
pub(crate) fn spawn(particle: &mut Particle, seed: u32, context: &StepContext<'_>) -> bool {
    let effect = context.effect;
    *particle = Particle {
        seed,
        tint: context.tint,
        ..Particle::default()
    };
    if context.amount_ratio < 1.0 && unit_random(seed, SALT_RATIO) >= context.amount_ratio {
        return false;
    }
    particle.lifetime = max(
        effect.lifetime * (1.0 - (effect.lifetime_randomness * unit_random(seed, SALT_LIFETIME))),
        MINIMUM_LIFETIME,
    );
    let local_position = shape_point(&effect.emission, seed) + effect.emission.offset;
    let local_velocity = spread_direction(effect, seed)
        * parameter_random(effect, ParameterId::InitialVelocity, seed);
    if context.local {
        particle.position = local_position;
        particle.velocity = local_velocity;
        particle.origin = Vec3::ZERO;
        particle.axis = WORLD_UP;
    } else {
        let rotation = rotation_of(&context.emission.basis);
        particle.position = context.emission.transform_point(local_position);
        particle.velocity =
            (rotation * local_velocity) + (context.emitter_velocity * effect.inherit_velocity);
        particle.origin = context.emission.origin;
        particle.axis = rotation.y;
        if effect.collision.mode != CollisionMode::Disabled
            && let Some(collider) = context.collider
            && let Some(contact) = collider.sweep(particle.origin, particle.position)
        {
            particle.position = particle.origin + ((contact.position - particle.origin) * 0.9);
        }
    }
    particle.active = true;
    apply_display(particle, context);
    true
}

/// Advances a particle by `step` applying forces, wind, damping, turbulence,
/// controlled velocity and collision. Returns whether the particle died or
/// collided and where.
pub(crate) fn integrate(particle: &mut Particle, step: f32, context: &StepContext<'_>) -> Outcome {
    let effect = context.effect;
    let mut outcome = Outcome::default();
    particle.age += step;
    if particle.age >= particle.lifetime {
        outcome.died = true;
        outcome.position = context.world_point(particle.position);
        outcome.velocity = context.world_vector(particle.velocity);
        particle.active = false;
        return outcome;
    }
    let offset = particle.age / particle.lifetime;
    let seed = particle.seed;
    let value = |id: ParameterId| parameter_value(effect, id, seed, offset);

    let diff = particle.position - particle.origin;
    let radial = safe_normalize(diff, Vec3::ZERO);
    let tangent = safe_normalize(particle.axis.cross(diff), Vec3::ZERO);
    let heading = safe_normalize(particle.velocity, Vec3::ZERO);
    let force = effect.gravity
        + (heading * value(ParameterId::LinearAcceleration))
        + (radial * value(ParameterId::RadialAcceleration))
        + (tangent * value(ParameterId::TangentialAcceleration));
    particle.velocity += force * step;
    if effect.wind_influence > 0.0 {
        let pull = 1.0 - (-effect.wind_influence * WIND_RESPONSE * step).exp();
        particle.velocity.x += (context.wind.x - particle.velocity.x) * pull;
        particle.velocity.z += (context.wind.z - particle.velocity.z) * pull;
        particle.velocity.y += context.wind.y * effect.wind_influence * WIND_RESPONSE * step;
    }

    let damping = value(ParameterId::Damping);
    if damping > 0.0 {
        let speed = particle.velocity.length();
        if speed > 0.0 {
            particle.velocity *= max(speed - (damping * step), 0.0) / speed;
        }
    }

    let turbulence = &effect.turbulence;
    if turbulence.enabled {
        let rate = 1.0
            + (turbulence.speed_random * ((unit_random(seed, SALT_TURBULENCE_SPEED) * 2.0) - 1.0));
        let sample_point = (particle.position / max(turbulence.scale, 1e-3))
            + (turbulence.speed * (context.time * rate));
        let direction = safe_normalize(curl_noise(sample_point), Vec3::ZERO);
        let influence = clamp(value(ParameterId::TurbulenceInfluence), 0.0, 1.0);
        let blend = 1.0 - (1.0 - influence).powf(step * TURBULENCE_REFERENCE_RATE);
        let speed = particle.velocity.length();
        particle.velocity = particle.velocity.lerp(direction * speed, blend)
            + (direction * (turbulence.strength * step));
    }

    let controlled = (radial * value(ParameterId::RadialVelocity))
        + (particle.axis.cross(diff) * (value(ParameterId::OrbitVelocity) * TWO_PI));
    let from = particle.position;
    let to = from + ((particle.velocity + controlled) * step);
    particle.position = to;

    if effect.collision.mode != CollisionMode::Disabled
        && let Some(collider) = context.collider
        && let Some(contact) = collider.sweep(context.world_point(from), context.world_point(to))
    {
        outcome.position = contact.position;
        let mut velocity = context.world_vector(particle.velocity);
        if effect.collision.mode == CollisionMode::HideOnContact {
            outcome.collided = true;
            outcome.velocity = velocity;
            particle.active = false;
            outcome.died = true;
            return outcome;
        }
        let radius = if effect.collision.use_scale {
            particle.size * 0.5 * context.size_scale
        } else {
            0.0
        };
        let world_rest = contact.position + (contact.normal * (radius + CONTACT_OFFSET));
        let normal = contact.normal;
        let into = velocity.dot(normal);
        outcome.collided = -into > IMPACT_SPEED;
        if into < 0.0 {
            let slide = velocity - (normal * into);
            velocity = (slide * (1.0 - effect.collision.friction))
                - (normal * (into * effect.collision.bounce));
        }
        if context.local {
            let to_local = context.to_world.basis.inverse();
            particle.position = to_local * (world_rest - context.to_world.origin);
            particle.velocity = to_local * velocity;
        } else {
            particle.position = world_rest;
            particle.velocity = velocity;
        }
        outcome.velocity = velocity;
    }

    particle.spin += radians(value(ParameterId::AngularVelocity)) * step;
    apply_display(particle, context);
    outcome
}
