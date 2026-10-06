//! The particles, particle fields and particle lights of a frame.

use voxel_math::{Transform, Vec3, select_clamp, select_max, select_min};
use voxel_render::frame::{
    Color, FieldSettings, FieldState, Light, LightKind, PARTICLE_FIELD_RAMP_SAMPLES,
    PARTICLE_IMPACT_SAMPLES, Particle, ParticleField, ParticleFieldCover, ParticleImpact,
    ParticleStyle,
};
use voxel_slot::Handle;

use super::curve::{Curve, Gradient, Rgba};

/// The most particles a field holds.
const FIELD_MAX_COUNT: u32 = 262_144;

/// The most impact bursts a field shows.
const IMPACT_MAX_COUNT: u32 = 65_536;

/// The shortest lifetime an impact burst is given.
const MIN_IMPACT_LIFETIME: f32 = 0.01;

/// A particle as the simulation holds it; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Simulated {
    /// World or local position.
    pub position: Vec3,
    /// Velocity.
    pub velocity: Vec3,
    /// Position the particle was emitted at.
    pub origin: Vec3,
    /// Axis the particle spins around.
    pub axis: Vec3,
    /// Colour.
    pub color: Color,
    /// Opacity.
    pub alpha: f32,
    /// Colour the particle was tinted with.
    pub tint: Color,
    /// Rotation in radians.
    pub angle: f32,
    /// Rotation speed.
    pub spin: f32,
    /// Size in metres.
    pub size: f32,
    /// Seconds lived.
    pub age: f32,
    /// Seconds to live.
    pub lifetime: f32,
    /// Time to the next sub particle.
    pub sub_timer: f32,
    /// Seed of the particle's random values.
    pub seed: u32,
    /// Whether the particle is alive; a `bool`.
    pub active: u8,
}

/// The light an effect gives off.
#[derive(Clone, Copy, Debug)]
pub struct EffectLight {
    /// Whether the effect has a light.
    pub enabled: bool,
    /// Colour.
    pub color: Color,
    /// Energy.
    pub energy: f32,
    /// Reach in metres.
    pub range: f32,
    /// Emitter radius.
    pub size: f32,
    /// Share of the energy that flickers.
    pub flicker: f32,
    /// Whether the light casts shadows.
    pub shadow: bool,
}

/// What an emitter at a collision spawns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubEmitter {
    /// Nothing, or something that is not at a collision.
    Other,
    /// A sub effect where a particle lands.
    AtCollision,
}

/// The parts of a particle effect that a frame reads.
#[derive(Clone, Copy, Debug)]
pub struct EffectSource<'a> {
    /// Particles an emitter holds at full amount.
    pub amount: u32,
    /// Seconds a particle lives.
    pub lifetime: f32,
    /// Whether particles are simulated in the emitter's space.
    pub local_coords: bool,
    /// Share of the wind that moves the effect.
    pub wind_influence: f32,
    /// The effect's colour.
    pub color: Color,
    /// How the particles look.
    pub draw: ParticleStyle,
    /// The field settings.
    pub field: FieldSettings,
    /// The light.
    pub light: EffectLight,
    /// What the sub emitter does.
    pub sub_emitter: SubEmitter,
    /// Smallest scale of the effect's scale parameter.
    pub scale_minimum: f32,
    /// Largest scale of the effect's scale parameter.
    pub scale_maximum: f32,
    /// Scale over life.
    pub scale_curve: Curve<'a>,
    /// Opacity over life.
    pub alpha_curve: Curve<'a>,
    /// Colour over life.
    pub color_ramp: Gradient<'a>,
    /// Colour at birth.
    pub color_initial_ramp: Gradient<'a>,
}

/// An emitter as the scene holds it, with its effect.
#[derive(Clone, Copy)]
pub struct EmitterSource<'a> {
    /// The entity that owns the emitter; invalid for none.
    pub owner: Handle,
    /// Whether the emitter is enabled.
    pub enabled: bool,
    /// Whether the emitter is suspended.
    pub suspended: bool,
    /// The emitter's effect, when it is live.
    pub effect: Option<&'a EffectSource<'a>>,
    /// The effect spawned at the end of a particle's life or at a collision,
    /// when it is live.
    pub sub_effect: Option<&'a EffectSource<'a>>,
    /// The emitter's global transform.
    pub transform: Transform,
    /// Tint of the emitter.
    pub tint: Color,
    /// Seed of the emitter.
    pub seed: u32,
    /// Share of the effect's amount that is emitted.
    pub amount_ratio: f32,
    /// Whether the emitter emits.
    pub emitting: bool,
    /// The carried motion of a field.
    pub field_state: FieldState,
    /// Seconds the emitter has run.
    pub elapsed: f32,
    /// Particles alive.
    pub alive: u32,
    /// The emitter's particles.
    pub particles: &'a [Simulated],
    /// The sub emitter's particles.
    pub sub_particles: &'a [Simulated],
}

/// Space that particles are simulated in, with the scale applied to their
/// sizes.
struct Space {
    /// The emitter's transform.
    transform: Transform,
    /// Scale applied to sizes.
    size_scale: f32,
    /// Whether particles are in local space.
    local: bool,
}

impl Space {
    /// World space, which leaves particles as they are.
    const WORLD: Self = Self {
        transform: Transform::IDENTITY,
        size_scale: 1.0,
        local: false,
    };
}

/// Where the particles, styles, fields and lights of a frame are appended.
pub struct Sink<'a> {
    /// The particles' room; the caller sizes it to hold every particle.
    pub particles: &'a mut [Particle],
    /// How many particles are written.
    pub particle_count: usize,
    /// The styles particles refer to.
    pub styles: Vec<ParticleStyle>,
    /// The fields.
    pub fields: Vec<ParticleField>,
    /// The lights, to which particle lights are appended.
    pub lights: &'a mut Vec<Light>,
}

/// The lengths of a basis's axes, the first negated when it mirrors.
fn basis_scale(transform: &Transform) -> Vec3 {
    let basis = &transform.basis;
    let scale = Vec3::new(basis.x.length(), basis.y.length(), basis.z.length());
    if basis.determinant() < 0.0 {
        Vec3::new(-scale.x, scale.y, scale.z)
    } else {
        scale
    }
}

/// Multiplies two colours per channel.
fn multiply(a: Color, b: Color) -> Color {
    Color::new(a.r * b.r, a.g * b.g, a.b * b.b)
}

/// Counts the particles of a field for an amount ratio.
pub fn field_count(field: &FieldSettings, amount_ratio: f32) -> u32 {
    if !field.enabled || amount_ratio.is_nan() || amount_ratio <= 0.0 {
        return 0;
    }
    if field.density.is_nan() || field.density <= 0.0 {
        return 0;
    }
    let volume = field.extents.x * field.extents.y * field.extents.z;
    let wanted = (field.density * volume * select_min(amount_ratio, 1.0)).ceil();
    select_min(wanted, FIELD_MAX_COUNT as f32) as u32
}

/// Counts the impact bursts of a field with the given number of drops.
pub fn impact_count(field: &FieldSettings, drops: u32) -> u32 {
    if field.cover != ParticleFieldCover::Stop
        || field.impact_ratio.is_nan()
        || field.impact_ratio <= 0.0
        || drops == 0
    {
        return 0;
    }
    let wanted = (drops as f32 * field.impact_ratio).ceil();
    select_min(wanted, IMPACT_MAX_COUNT as f32) as u32
}

impl Sink<'_> {
    /// Appends the active, visible particles, transformed out of local space
    /// when required.
    fn append_particles(&mut self, source: &[Simulated], style: u32, space: &Space) {
        for particle in source {
            if particle.active == 0 || particle.alpha <= 0.0 || particle.size <= 0.0 {
                continue;
            }
            let Some(slot) = self.particles.get_mut(self.particle_count) else {
                return;
            };
            let (position, velocity) = if space.local {
                (
                    space.transform.transform_point(particle.position),
                    space.transform.basis.apply(particle.velocity),
                )
            } else {
                (particle.position, particle.velocity)
            };
            *slot = Particle {
                position,
                size: particle.size * space.size_scale,
                velocity,
                angle: particle.angle,
                color: particle.color,
                alpha: particle.alpha,
                style,
                seed: particle.seed,
                age: if particle.lifetime > 0.0 {
                    particle.age / particle.lifetime
                } else {
                    0.0
                },
            };
            self.particle_count += 1;
        }
    }

    /// Appends a point light at the alpha-weighted centre of an emitter's
    /// particles; nothing when no particle is visible.
    fn append_particle_light(
        &mut self,
        effect: &EffectSource<'_>,
        emitter: &EmitterSource<'_>,
        space: &Space,
    ) {
        let light = &effect.light;
        let mut weight = 0.0_f32;
        let mut centre = Vec3::ZERO;
        for particle in emitter.particles {
            if particle.active != 0 && particle.alpha > 0.0 {
                weight += particle.alpha;
                centre += particle.position * particle.alpha;
            }
        }
        if weight <= 0.0 {
            return;
        }
        centre = centre / weight;
        let strength = select_min(2.0 * weight / select_max_count(effect.amount), 1.0);
        let position = if space.local {
            space.transform.transform_point(centre)
        } else {
            centre
        };
        self.lights.push(Light {
            kind: LightKind::Point,
            position,
            color: light.color,
            energy: light.energy * strength * flicker_of(light.flicker, emitter.elapsed),
            range: light.range,
            source_radius: light.size,
            shadow: light.shadow,
            lights_scene: true,
            in_sky: false,
            ..Light::default()
        });
    }

    /// Appends a field effect when its emitter emits and the field has
    /// particles.
    fn append_field(&mut self, effect: &EffectSource<'_>, emitter: &EmitterSource<'_>, wind: Vec3) {
        if !emitter.emitting {
            return;
        }
        let count = field_count(&effect.field, emitter.amount_ratio);
        if count == 0 {
            return;
        }
        let mut field = ParticleField {
            field: effect.field,
            style: effect.draw,
            center: emitter.transform.origin,
            wind: wind * effect.wind_influence,
            color: multiply(effect.color, emitter.tint),
            seed: emitter.seed,
            count,
            state: emitter.field_state,
            ..ParticleField::default()
        };
        bake_palette(effect, &mut field);
        if let Some(sub) = emitter.sub_effect
            && effect.sub_emitter == SubEmitter::AtCollision
            && effect.field.cover == ParticleFieldCover::Stop
        {
            field.impact.count = impact_count(&effect.field, count);
            bake_impact(sub, &mut field.impact);
        }
        self.fields.push(field);
    }

    /// Appends the particles, styles and light of one emitter, or its field.
    pub fn append_emitter(&mut self, emitter: &EmitterSource<'_>, wind: Vec3) {
        let Some(effect) = emitter.effect else {
            return;
        };
        if effect.field.enabled {
            self.append_field(effect, emitter, wind);
            return;
        }
        if emitter.alive == 0 {
            return;
        }
        let scale = basis_scale(&emitter.transform);
        let space = Space {
            transform: emitter.transform,
            size_scale: (scale.x + scale.y + scale.z) / 3.0,
            local: effect.local_coords,
        };
        let style = self.styles.len() as u32;
        self.styles.push(effect.draw);
        self.append_particles(emitter.particles, style, &space);
        if effect.light.enabled {
            self.append_particle_light(effect, emitter, &space);
        }
        if let Some(sub) = emitter.sub_effect
            && !emitter.sub_particles.is_empty()
        {
            let sub_style = self.styles.len() as u32;
            self.styles.push(sub.draw);
            self.append_particles(emitter.sub_particles, sub_style, &Space::WORLD);
        }
    }
}

/// The effect's amount, at least one, as a float.
fn select_max_count(amount: u32) -> f32 {
    amount.max(1) as f32
}

/// Computes the brightness factor of a flickering particle light.
fn flicker_of(amount: f32, seconds: f32) -> f32 {
    if amount <= 0.0 {
        return 1.0;
    }
    let wave = ((seconds * 17.3).sin() * 0.5)
        + (((seconds * 7.1) + 1.3).sin() * 0.3)
        + (((seconds * 29.7) + 2.1).sin() * 0.2);
    1.0 - (amount * (0.5 + (0.5 * wave)))
}

/// Samples the initial colour ramp of an effect into the field palette.
fn bake_palette(effect: &EffectSource<'_>, field: &mut ParticleField) {
    for sample in 0..PARTICLE_FIELD_RAMP_SAMPLES {
        let mut color = Rgba::default();
        if !effect.color_initial_ramp.is_empty() {
            let offset = sample as f32 / (PARTICLE_FIELD_RAMP_SAMPLES - 1) as f32;
            color = effect.color_initial_ramp.sample(offset);
        }
        field.palette[sample] = color.color;
        field.palette_alpha[sample] = color.alpha;
    }
}

/// Bakes the colour, opacity and scale over life of a sub effect into an
/// impact description.
fn bake_impact(sub: &EffectSource<'_>, impact: &mut ParticleImpact) {
    impact.style = sub.draw;
    impact.lifetime = select_max(sub.lifetime, MIN_IMPACT_LIFETIME);
    impact.size = sub.draw.size;
    impact.scale_minimum = sub.scale_minimum;
    impact.scale_maximum = sub.scale_maximum;
    for sample in 0..PARTICLE_IMPACT_SAMPLES {
        let offset = sample as f32 / (PARTICLE_IMPACT_SAMPLES - 1) as f32;
        let mut color = Rgba {
            color: sub.color,
            alpha: 1.0,
        };
        if !sub.color_ramp.is_empty() {
            let ramp = sub.color_ramp.sample(offset);
            color.color = multiply(color.color, ramp.color);
            color.alpha *= ramp.alpha;
        }
        color.alpha *= sub.alpha_curve.sample(offset);
        impact.color[sample] = color.color;
        impact.alpha[sample] = select_clamp(color.alpha, 0.0, 1.0);
        impact.scale[sample] = sub.scale_curve.sample(offset);
    }
}
