//! The assembly of a render frame from what a scene holds.
//!
//! The scene's components stay with their owners. A caller flattens the
//! current camera, the lights, the environment's sky, the voxel grids' owners
//! and the particle emitters into [`Inputs`]; [`assemble`] decides what the
//! frame holds and in what order: which components are active in the hierarchy,
//! how a light is converted, how the atmosphere dims the sky lights, which one
//! casts the cloud shadow, and what each emitter contributes in particles,
//! styles, fields and lights.

mod curve;
mod light;
mod particles;

use voxel_math::Vec3;
use voxel_render::frame::{Camera, Extent, Light, Particle, ParticleField, ParticleStyle};
use voxel_slot::Handle;

use crate::camera::CameraSource;
use crate::world::World;

pub use curve::{Curve, CurvePoint, Gradient, GradientStop, Rgba};
pub use light::{LightSource, Sky, SkyMode};
pub use particles::{
    EffectLight, EffectSource, EmitterSource, Simulated, SubEmitter, field_count, impact_count,
};

/// Everything a frame is assembled from.
pub struct Inputs<'a> {
    /// Size of the target the frame is rendered at.
    pub extent: Extent,
    /// The current camera and the entity that owns it, when there is one.
    pub camera: Option<(Handle, CameraSource)>,
    /// The lights: the directional ones, then the point ones, then the spot
    /// ones, each in the order the scene holds them.
    pub lights: &'a [LightSource],
    /// The environment's sky.
    pub sky: Sky,
    /// The entity that owns each voxel grid, in the order the scene holds them.
    pub grid_owners: &'a [Handle],
    /// The particle emitters in the order the scene holds them.
    pub emitters: &'a [EmitterSource<'a>],
    /// The wind of the weather.
    pub wind: Vec3,
}

/// What a frame holds besides the particles, which the caller's buffer holds.
pub struct Assembled {
    /// The camera, when the current one is active.
    pub camera: Option<Camera>,
    /// The scene's lights, then the particle lights.
    pub lights: Vec<Light>,
    /// For each voxel grid, whether the frame draws it.
    pub active_grids: Vec<bool>,
    /// The styles the particles refer to.
    pub styles: Vec<ParticleStyle>,
    /// The particle fields.
    pub fields: Vec<ParticleField>,
    /// How many particles were written to the caller's buffer.
    pub particle_count: usize,
}

/// Returns width over height, or one for an empty extent.
fn aspect_ratio(extent: Extent) -> f32 {
    if extent.width == 0 || extent.height == 0 {
        return 1.0;
    }
    extent.width as f32 / extent.height as f32
}

/// Whether an entity is live and active in the hierarchy.
fn active(world: &World, entity: Handle) -> bool {
    world
        .get(entity)
        .is_some_and(|value| value.active_in_hierarchy)
}

/// Assembles a frame.
///
/// The scene's transforms must be resolved before the inputs are flattened.
/// The particles are written to `particles`, which must hold every particle
/// the emitters hold; any beyond its length are dropped.
pub fn assemble(world: &World, inputs: &Inputs<'_>, particles: &mut [Particle]) -> Assembled {
    let camera = inputs
        .camera
        .filter(|(owner, _)| active(world, *owner))
        .map(|(_, source)| source.capture(aspect_ratio(inputs.extent)));

    let mut lights: Vec<Light> = inputs
        .lights
        .iter()
        .filter(|source| source.enabled && active(world, source.owner))
        .map(light::convert)
        .collect();
    light::apply_atmosphere(
        &mut lights,
        &inputs.sky,
        camera.map_or(0.0, |value| value.position.y),
    );
    light::choose_cloud_shadow_light(&mut lights, &inputs.sky);

    let active_grids = inputs
        .grid_owners
        .iter()
        .map(|owner| active(world, *owner))
        .collect();

    let mut sink = particles::Sink {
        particles,
        particle_count: 0,
        styles: Vec::new(),
        fields: Vec::new(),
        lights: &mut lights,
    };
    for emitter in inputs.emitters {
        let hidden = !emitter.enabled
            || emitter.suspended
            || (emitter.owner.is_valid() && !active(world, emitter.owner));
        if !hidden {
            sink.append_emitter(emitter, inputs.wind);
        }
    }
    let (styles, fields, particle_count) = (sink.styles, sink.fields, sink.particle_count);
    Assembled {
        camera,
        lights,
        active_grids,
        styles,
        fields,
        particle_count,
    }
}
