//! The particle layouts the shaders read.

use voxel_math::Vec3;

use crate::frame::{
    Color, PARTICLE_FIELD_RAMP_SAMPLES as FIELD_RAMP_SAMPLES,
    PARTICLE_IMPACT_SAMPLES as IMPACT_SAMPLES, Particle, ParticleBillboard as Billboard,
    ParticleBlend as Blend, ParticleField, ParticleFieldCover as Cover, ParticleImpact,
    ParticleShading as Shading, ParticleSprite as Sprite, ParticleStyle,
};

/// The style flag for self shadowing.
const STYLE_SELF_SHADOW: u32 = 1;

/// The style flag for receiving shadows.
const STYLE_RECEIVE_SHADOWS: u32 = 2;

/// The style flag of sprites that the voxels cut off.
const STYLE_CLIPPED: u32 = 4;

/// The field flag for additive blending.
const FIELD_ADDITIVE: u32 = 1;

/// The field flag for stopping at cover.
const FIELD_COVER_STOP: u32 = 2;

/// The field flag for analytic shading.
const FIELD_ANALYTIC: u32 = 4;

/// One simulated particle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuParticle {
    /// World position.
    pub position: [f32; 3],
    /// Size in metres.
    pub size: f32,
    /// World velocity.
    pub velocity: [f32; 3],
    /// Rotation in radians.
    pub angle: f32,
    /// Colour.
    pub color: [f32; 3],
    /// Opacity.
    pub alpha: f32,
    /// Index of the particle's style.
    pub style: u32,
    /// Seed of the particle's random values.
    pub seed: u32,
    /// Fraction of the particle's life elapsed.
    pub age: f32,
    /// Padding to 64 bytes.
    pub padding: u32,
}

impl From<&Particle> for GpuParticle {
    /// Converts a frame particle.
    fn from(particle: &Particle) -> Self {
        Self {
            position: particle.position.to_array(),
            size: particle.size,
            velocity: particle.velocity.to_array(),
            angle: particle.angle,
            color: [particle.color.r, particle.color.g, particle.color.b],
            alpha: particle.alpha,
            style: particle.style,
            seed: particle.seed,
            age: particle.age,
            padding: 0,
        }
    }
}

/// The appearance of a set of particles.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuStyle {
    /// Sprite shape.
    pub sprite: u32,
    /// Billboard mode.
    pub billboard: u32,
    /// Shading mode.
    pub shading: u32,
    /// Blend mode, one for additive.
    pub blend: u32,
    /// Energy multiplier.
    pub energy: f32,
    /// Emission.
    pub emission: f32,
    /// Stretch along the velocity.
    pub velocity_stretch: f32,
    /// Distance over which the particle fades into surfaces.
    pub soft_distance: f32,
    /// Density of the smoke it adds to the volume.
    pub density: f32,
    /// Self shadow and receive shadow flags.
    pub flags: u32,
    /// Share of the ambient light.
    pub ambient_share: f32,
    /// Forward scattering anisotropy.
    pub anisotropy: f32,
    /// Scattering floor.
    pub scatter_floor: f32,
    /// Padding to 64 bytes.
    pub padding: [f32; 3],
}

impl From<&ParticleStyle> for GpuStyle {
    /// Converts a style, packing the shadow flags.
    fn from(style: &ParticleStyle) -> Self {
        Self {
            sprite: style.sprite as u32,
            billboard: style.billboard as u32,
            shading: style.shading as u32,
            blend: style.blend as u32,
            energy: style.energy,
            emission: style.emission,
            velocity_stretch: style.velocity_stretch,
            soft_distance: style.soft_distance,
            density: style.density,
            flags: (if style.self_shadow {
                STYLE_SELF_SHADOW
            } else {
                0
            }) | (if style.receive_shadows {
                STYLE_RECEIVE_SHADOWS
            } else {
                0
            }) | (if style.clipped { STYLE_CLIPPED } else { 0 }),
            ambient_share: style.ambient_share,
            anisotropy: style.scatter_anisotropy,
            scatter_floor: style.scatter_floor,
            padding: [0.0; 3],
        }
    }
}

/// The light a particle receives as an order one spherical harmonic per channel.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuLighting {
    /// Red coefficients.
    pub red: [f32; 4],
    /// Green coefficients.
    pub green: [f32; 4],
    /// Blue coefficients.
    pub blue: [f32; 4],
}

/// A stateless field of particles with its palette and impact bursts.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuField {
    /// Centre of the box.
    pub center: [f32; 3],
    /// Seed of the random streams.
    pub seed: u32,
    /// Size of the box.
    pub extents: [f32; 3],
    /// Particles in the field.
    pub count: u32,
    /// Particle velocity.
    pub velocity: [f32; 3],
    /// Spread of the speed.
    pub speed_random: f32,
    /// How far the field has travelled.
    pub travel: [f32; 3],
    /// Spread of the size.
    pub size_random: f32,
    /// How far the wind has drifted the field.
    pub drift: [f32; 3],
    /// Particle size.
    pub size: f32,
    /// Wind velocity.
    pub wind: [f32; 3],
    /// Stretch along the velocity.
    pub stretch: f32,
    /// Sway amplitude.
    pub sway: [f32; 3],
    /// Opacity.
    pub alpha: f32,
    /// Colour.
    pub color: [f32; 3],
    /// Energy multiplier.
    pub energy: f32,
    /// Sway and twinkle phases.
    pub phase: [f32; 3],
    /// Twinkle strength.
    pub twinkle: f32,
    /// Share of the box that fades at its edge.
    pub edge_fade: f32,
    /// Camera distance where the near fade starts.
    pub near_start: f32,
    /// Camera distance where the near fade ends.
    pub near_end: f32,
    /// Narrowest drawn width in pixels.
    pub minimum_pixels: f32,
    /// Sprite shape.
    pub sprite: u32,
    /// Billboard mode.
    pub billboard: u32,
    /// Additive, cover stop and analytic flags.
    pub flags: u32,
    /// Emission.
    pub emission: f32,
    /// Share of the ambient light.
    pub ambient_share: f32,
    /// Forward scattering anisotropy.
    pub anisotropy: f32,
    /// Scattering floor.
    pub scatter_floor: f32,
    /// Seconds on the field's wrapped clock.
    pub clock: f32,
    /// Impact bursts.
    pub impact_count: u32,
    /// Seconds a burst lives.
    pub impact_lifetime: f32,
    /// Burst size.
    pub impact_size: f32,
    /// Smallest burst scale.
    pub impact_scale_minimum: f32,
    /// Largest burst scale.
    pub impact_scale_maximum: f32,
    /// Burst sprite shape.
    pub impact_sprite: u32,
    /// Burst billboard mode.
    pub impact_billboard: u32,
    /// Burst flags.
    pub impact_flags: u32,
    /// Burst energy.
    pub impact_energy: f32,
    /// Burst emission.
    pub impact_emission: f32,
    /// Burst ambient share.
    pub impact_ambient_share: f32,
    /// Burst anisotropy.
    pub impact_anisotropy: f32,
    /// Burst scattering floor.
    pub impact_scatter_floor: f32,
    /// Padding to the palette.
    pub padding: [f32; 3],
    /// Colour and opacity over the particle's life.
    pub palette: [[f32; 4]; FIELD_RAMP_SAMPLES],
    /// Colour and opacity over a burst's life.
    pub impact_color: [[f32; 4]; IMPACT_SAMPLES],
    /// Scale over a burst's life, four to a row.
    pub impact_scale: [[f32; 4]; IMPACT_SAMPLES / 4],
}

const _: () = assert!(size_of::<GpuField>() == 672);
const _: () = assert!(size_of::<GpuParticle>() == 64);
const _: () = assert!(size_of::<GpuStyle>() == 64);

/// A vector as an array.
fn vec3_array(vector: Vec3) -> [f32; 3] {
    vector.to_array()
}

/// A colour and opacity as a row.
fn row(color: Color, alpha: f32) -> [f32; 4] {
    [color.r, color.g, color.b, alpha]
}

/// The field shader's shape index of a sprite; sprites it cannot draw use zero.
fn field_shape(sprite: Sprite) -> u32 {
    match sprite {
        Sprite::Disc => 1,
        Sprite::Streak => 2,
        Sprite::Ring => 3,
        Sprite::Soft | Sprite::Smoke | Sprite::Cube | Sprite::Flame => 0,
    }
}

/// The field flags of a style.
fn field_flags(style: &ParticleStyle, cover_stop: bool) -> u32 {
    (if style.blend == Blend::Additive {
        FIELD_ADDITIVE
    } else {
        0
    }) | (if cover_stop { FIELD_COVER_STOP } else { 0 })
        | (if style.shading != Shading::Unlit {
            FIELD_ANALYTIC
        } else {
            0
        })
}

/// Whether a billboard stretches along the velocity.
fn stretches(billboard: Billboard) -> bool {
    billboard == Billboard::Velocity
}

impl GpuField {
    /// Writes the burst fields of `impact`.
    fn write_impact(&mut self, impact: &ParticleImpact) {
        self.impact_count = impact.count;
        self.impact_lifetime = impact.lifetime;
        self.impact_size = impact.size;
        self.impact_scale_minimum = impact.scale_minimum;
        self.impact_scale_maximum = impact.scale_maximum;
        self.impact_sprite = field_shape(impact.style.sprite);
        self.impact_billboard = impact.style.billboard as u32;
        self.impact_flags = field_flags(&impact.style, false);
        self.impact_energy = impact.style.energy;
        self.impact_emission = impact.style.emission;
        self.impact_ambient_share = impact.style.ambient_share;
        self.impact_anisotropy = impact.style.scatter_anisotropy;
        self.impact_scatter_floor = impact.style.scatter_floor;
        for sample in 0..IMPACT_SAMPLES {
            self.impact_color[sample] = row(impact.color[sample], impact.alpha[sample]);
            self.impact_scale[sample / 4][sample % 4] = impact.scale[sample];
        }
    }
}

impl From<&ParticleField> for GpuField {
    /// Converts a field, its palette and its optional impact burst.
    fn from(source: &ParticleField) -> Self {
        let field = &source.field;
        let style = &source.style;
        let mut out = <Self as bytemuck::Zeroable>::zeroed();
        out.center = source.center.to_array();
        out.seed = source.seed;
        out.extents = vec3_array(field.extents);
        out.count = source.count;
        out.velocity = vec3_array(field.velocity);
        out.speed_random = field.speed_random;
        out.travel = vec3_array(source.state.travel);
        out.size_random = field.size_random;
        out.drift = vec3_array(source.state.drift);
        out.size = style.size;
        out.wind = source.wind.to_array();
        out.stretch = if stretches(style.billboard) {
            style.velocity_stretch
        } else {
            0.0
        };
        out.sway = vec3_array(field.sway);
        out.alpha = field.alpha;
        out.color = source.color.to_vec3().to_array();
        out.energy = style.energy;
        out.phase = vec3_array(source.state.phase);
        out.twinkle = field.twinkle;
        out.edge_fade = field.edge_fade;
        out.near_start = field.near_fade_start;
        out.near_end = field.near_fade_end;
        out.minimum_pixels = field.minimum_pixels;
        out.sprite = field_shape(style.sprite);
        out.billboard = style.billboard as u32;
        out.flags = field_flags(style, field.cover == Cover::Stop);
        out.emission = style.emission;
        out.ambient_share = style.ambient_share;
        out.anisotropy = style.scatter_anisotropy;
        out.scatter_floor = style.scatter_floor;
        out.clock = source.state.clock;
        for sample in 0..FIELD_RAMP_SAMPLES {
            out.palette[sample] = row(source.palette[sample], source.palette_alpha[sample]);
        }
        if source.impact.count > 0 {
            out.write_impact(&source.impact);
        }
        out
    }
}
