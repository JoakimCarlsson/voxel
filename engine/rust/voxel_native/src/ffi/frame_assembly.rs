//! The render frame assembly call: the scene's current camera, lights, sky,
//! grid owners and particle emitters go in as arrays the caller flattened, and
//! the frame's camera, lights, grid mask, particle styles, particles and
//! particle fields come out in arrays the caller sized.
//!
//! Every pointer is to memory the caller owns, read or written during the call
//! and never kept. The entity world a token names decides what is active.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use voxel_math::{Transform, Vec3, projection::ClipRange};
use voxel_render::frame::{
    Atmosphere, Camera, Color, Extent, FieldState, Light, LightKind, Particle, ParticleField,
    ParticleStyle,
};
use voxel_scene::{
    CameraSource, Curve, CurvePoint, EffectLight, EffectSource, EmitterSource, Gradient,
    GradientStop, Inputs, LightSource, Simulated, Sky, SkyMode, SubEmitter, assemble,
};

use super::audio_types::HandleC;
use super::entities::with_world;
use super::render_frame::{
    AtmosphereC, FieldSettingsC, FieldStateC, ParticleStyleC, WireError, field_settings, style,
};

/// The frame was assembled.
const STATUS_OK: i32 = 0;

/// A pointer was null where a count asked for elements, or the call itself was
/// given none: `std::invalid_argument`.
const STATUS_NULL: i32 = 0x0201;

/// An enumeration held an unknown discriminant: `std::invalid_argument`.
const STATUS_ENUM: i32 = 0x0202;

/// An output array was smaller than the frame needs: `std::length_error`.
const STATUS_CAPACITY: i32 = 0x0304;

/// The entity world is not known: `std::invalid_argument`.
const STATUS_WORLD: i32 = 0x0205;

/// The call panicked.
const STATUS_PANIC: i32 = 0xFF00;

/// Mirrors `FrameCamera`: the current camera.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CameraSourceC {
    /// The global transform.
    pub transform: Transform,
    /// One for an orthographic projection.
    pub orthographic: u32,
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    /// Height of an orthographic view volume.
    pub size: f32,
    /// Near plane.
    pub z_near: f32,
    /// Far plane.
    pub z_far: f32,
    /// One to keep the width when the aspect changes.
    pub keep_width: u32,
    /// Offset along the right axis.
    pub h_offset: f32,
    /// Offset along the up axis.
    pub v_offset: f32,
}

/// Mirrors `FrameLight`: a light component.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LightSourceC {
    /// 0 directional, 1 point, 2 spot.
    pub kind: u32,
    /// The owning entity.
    pub owner: HandleC,
    /// One when the light is enabled.
    pub enabled: u32,
    /// The global transform.
    pub transform: Transform,
    /// Colour.
    pub color: Color,
    /// Energy.
    pub energy: f32,
    /// One when the light casts shadows.
    pub shadow: u32,
    /// Reach.
    pub range: f32,
    /// Emitter radius.
    pub size: f32,
    /// Spot cone angle in degrees.
    pub spot_angle: f32,
    /// Spot cone softness.
    pub spot_blend: f32,
    /// Directional angular size in degrees.
    pub angular_size: f32,
    /// 0 light and sky, 1 light only, 2 sky only.
    pub sky_mode: u32,
    /// One when a directional light may cast cloud shadows.
    pub cloud_shadow: u32,
}

/// Mirrors `FrameSky`: the settings of the environment the lights read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SkyC {
    /// One for the physical sky model.
    pub physical: u32,
    /// Haze.
    pub haze: f32,
    /// Ground colour.
    pub ground: Color,
    /// The authored atmosphere.
    pub atmosphere: AtmosphereC,
    /// One when clouds are drawn.
    pub clouds_enabled: u32,
    /// Cloud shadow strength.
    pub cloud_shadow: f32,
}

/// Mirrors `FrameCurve`: a curve of an effect.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CurveC {
    /// One for smooth blending.
    pub smooth: u32,
    /// The points, sorted by offset.
    pub points: *const CurvePoint,
    /// Points at `points`.
    pub count: usize,
}

/// Mirrors `FrameGradient`: a gradient of an effect.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GradientC {
    /// The stops, sorted by offset.
    pub stops: *const GradientStop,
    /// Stops at `stops`.
    pub count: usize,
}

/// Mirrors `FrameEffect`: what a frame reads of a particle effect.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EffectC {
    /// Particles at full amount.
    pub amount: u32,
    /// Seconds a particle lives.
    pub lifetime: f32,
    /// One when particles are in the emitter's space.
    pub local_coords: u32,
    /// Share of the wind that moves the effect.
    pub wind_influence: f32,
    /// The effect's colour.
    pub color: Color,
    /// How the particles look.
    pub draw: ParticleStyleC,
    /// The field settings.
    pub field: FieldSettingsC,
    /// One when the effect has a light.
    pub light_enabled: u32,
    /// Light colour.
    pub light_color: Color,
    /// Light energy.
    pub light_energy: f32,
    /// Light reach.
    pub light_range: f32,
    /// Light radius.
    pub light_size: f32,
    /// Light flicker.
    pub light_flicker: f32,
    /// One when the light casts shadows.
    pub light_shadow: u32,
    /// One when the sub emitter spawns at a collision.
    pub sub_at_collision: u32,
    /// Smallest scale.
    pub scale_minimum: f32,
    /// Largest scale.
    pub scale_maximum: f32,
    /// Scale over life.
    pub scale_curve: CurveC,
    /// Opacity over life.
    pub alpha_curve: CurveC,
    /// Colour over life.
    pub color_ramp: GradientC,
    /// Colour at birth.
    pub color_initial_ramp: GradientC,
}

/// Mirrors `FrameEmitter`: an emitter component.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EmitterC {
    /// The owning entity.
    pub owner: HandleC,
    /// One when the emitter is enabled.
    pub enabled: u32,
    /// One when it is suspended.
    pub suspended: u32,
    /// Index of its effect in the effects, or -1.
    pub effect: i32,
    /// Index of its sub effect in the effects, or -1.
    pub sub_effect: i32,
    /// The global transform.
    pub transform: Transform,
    /// The tint.
    pub tint: Color,
    /// The seed.
    pub seed: u32,
    /// Share of the amount emitted.
    pub amount_ratio: f32,
    /// One when emitting.
    pub emitting: u32,
    /// The carried motion of a field.
    pub field_state: FieldStateC,
    /// Seconds run.
    pub elapsed: f32,
    /// Particles alive.
    pub alive: u32,
    /// The particles.
    pub particles: *const Simulated,
    /// Particles at `particles`.
    pub particle_count: usize,
    /// The sub particles.
    pub sub_particles: *const Simulated,
    /// Particles at `sub_particles`.
    pub sub_particle_count: usize,
}

/// Mirrors `FrameInput`: everything a frame is assembled from.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameInputC {
    /// Target width in pixels.
    pub extent_width: u32,
    /// Target height in pixels.
    pub extent_height: u32,
    /// One when there is a current camera.
    pub has_camera: u32,
    /// The entity that owns the current camera.
    pub camera_owner: HandleC,
    /// The current camera.
    pub camera: CameraSourceC,
    /// The lights: directional, then point, then spot.
    pub lights: *const LightSourceC,
    /// Lights at `lights`.
    pub light_count: usize,
    /// The sky.
    pub sky: SkyC,
    /// The owner of each voxel grid.
    pub grid_owners: *const HandleC,
    /// Grids at `grid_owners`.
    pub grid_count: usize,
    /// The effects the emitters refer to.
    pub effects: *const EffectC,
    /// Effects at `effects`.
    pub effect_count: usize,
    /// The emitters.
    pub emitters: *const EmitterC,
    /// Emitters at `emitters`.
    pub emitter_count: usize,
    /// The wind.
    pub wind: Vec3,
}

/// Mirrors `FrameOutput`: where the frame is written.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameOutputC {
    /// Receives one when the frame has a camera.
    pub has_camera: u32,
    /// Receives the camera.
    pub camera: *mut Camera,
    /// Receives the lights.
    pub lights: *mut Light,
    /// Lights `lights` has room for.
    pub light_capacity: usize,
    /// Receives the number of lights.
    pub light_count: usize,
    /// Receives one byte per grid: one when the frame draws it.
    pub grid_active: *mut u8,
    /// Receives the particle styles.
    pub styles: *mut ParticleStyle,
    /// Styles `styles` has room for.
    pub style_capacity: usize,
    /// Receives the number of styles.
    pub style_count: usize,
    /// Receives the particles.
    pub particles: *mut Particle,
    /// Particles `particles` has room for.
    pub particle_capacity: usize,
    /// Receives the number of particles.
    pub particle_count: usize,
    /// Receives the particle fields.
    pub fields: *mut ParticleField,
    /// Fields `fields` has room for.
    pub field_capacity: usize,
    /// Receives the number of fields.
    pub field_count: usize,
}

const _: () = {
    assert!(size_of::<CameraSourceC>() == 80);
    assert!(size_of::<LightSourceC>() == 112);
    assert!(size_of::<SkyC>() == 64);
    assert!(size_of::<CurveC>() == 24);
    assert!(size_of::<GradientC>() == 16);
    assert!(size_of::<EffectC>() == 312);
    assert!(size_of::<EmitterC>() == 176);
    assert!(std::mem::offset_of!(EmitterC, particles) == 144);
    assert!(size_of::<Simulated>() == 108);
    assert!(size_of::<FrameInputC>() == 248);
    assert!(size_of::<FrameOutputC>() == 120);
};

/// The `count` elements at `pointer` as a slice; empty for a zero count, an
/// error for a null pointer with a nonzero count.
///
/// # Safety
///
/// When `count` is nonzero, `pointer` must point to `count` initialised
/// elements that stay valid and unchanged for `'a`.
unsafe fn elements<'a, T>(pointer: *const T, count: usize) -> Result<&'a [T], WireError> {
    if count == 0 {
        return Ok(&[]);
    }
    if pointer.is_null() {
        return Err(WireError::Null);
    }
    // SAFETY: the pointer is not null and the caller guarantees `count`
    // elements valid for `'a`.
    Ok(unsafe { slice::from_raw_parts(pointer, count) })
}

/// The `capacity` elements at `pointer` as a mutable slice; empty for a zero
/// capacity, an error for a null pointer with a nonzero capacity.
///
/// # Safety
///
/// When `capacity` is nonzero, `pointer` must be valid for reads and writes of
/// `capacity` elements for `'a`, with nothing else touching them.
unsafe fn room<'a, T>(pointer: *mut T, capacity: usize) -> Result<&'a mut [T], WireError> {
    if capacity == 0 {
        return Ok(&mut []);
    }
    if pointer.is_null() {
        return Err(WireError::Null);
    }
    // SAFETY: the pointer is not null and the caller guarantees `capacity`
    // elements valid for `'a`.
    Ok(unsafe { slice::from_raw_parts_mut(pointer, capacity) })
}

/// Reads a curve.
///
/// # Safety
///
/// The curve's points must satisfy [`elements`].
unsafe fn curve<'a>(value: &CurveC) -> Result<Curve<'a>, WireError> {
    Ok(Curve {
        smooth: value.smooth != 0,
        // SAFETY: guaranteed by the caller.
        points: unsafe { elements(value.points, value.count) }?,
    })
}

/// Reads a gradient.
///
/// # Safety
///
/// The gradient's stops must satisfy [`elements`].
unsafe fn gradient<'a>(value: &GradientC) -> Result<Gradient<'a>, WireError> {
    Ok(Gradient {
        // SAFETY: guaranteed by the caller.
        stops: unsafe { elements(value.stops, value.count) }?,
    })
}

/// Reads an effect.
///
/// # Safety
///
/// The curves' and gradients' arrays must satisfy [`elements`].
unsafe fn effect<'a>(value: &EffectC) -> Result<EffectSource<'a>, WireError> {
    Ok(EffectSource {
        amount: value.amount,
        lifetime: value.lifetime,
        local_coords: value.local_coords != 0,
        wind_influence: value.wind_influence,
        color: value.color,
        draw: style(&value.draw)?,
        field: field_settings(&value.field)?,
        light: EffectLight {
            enabled: value.light_enabled != 0,
            color: value.light_color,
            energy: value.light_energy,
            range: value.light_range,
            size: value.light_size,
            flicker: value.light_flicker,
            shadow: value.light_shadow != 0,
        },
        sub_emitter: if value.sub_at_collision != 0 {
            SubEmitter::AtCollision
        } else {
            SubEmitter::Other
        },
        scale_minimum: value.scale_minimum,
        scale_maximum: value.scale_maximum,
        // SAFETY: guaranteed by the caller.
        scale_curve: unsafe { curve(&value.scale_curve) }?,
        // SAFETY: guaranteed by the caller.
        alpha_curve: unsafe { curve(&value.alpha_curve) }?,
        // SAFETY: guaranteed by the caller.
        color_ramp: unsafe { gradient(&value.color_ramp) }?,
        // SAFETY: guaranteed by the caller.
        color_initial_ramp: unsafe { gradient(&value.color_initial_ramp) }?,
    })
}

/// Reads a light.
fn light(value: &LightSourceC) -> Result<LightSource, WireError> {
    let kind = match value.kind {
        0 => LightKind::Directional,
        1 => LightKind::Point,
        2 => LightKind::Spot,
        _ => return Err(WireError::Enum),
    };
    let sky_mode = match value.sky_mode {
        0 => SkyMode::LightAndSky,
        1 => SkyMode::LightOnly,
        2 => SkyMode::SkyOnly,
        _ => return Err(WireError::Enum),
    };
    Ok(LightSource {
        kind,
        owner: value.owner.into(),
        enabled: value.enabled != 0,
        transform: value.transform,
        color: value.color,
        energy: value.energy,
        shadow: value.shadow != 0,
        range: value.range,
        size: value.size,
        spot_angle: value.spot_angle,
        spot_blend: value.spot_blend,
        angular_size: value.angular_size,
        sky_mode,
        cloud_shadow: value.cloud_shadow != 0,
    })
}

impl CameraSourceC {
    /// Reads the camera.
    pub(super) fn source(&self) -> CameraSource {
        CameraSource {
            transform: self.transform,
            orthographic: self.orthographic != 0,
            fov_degrees: self.fov_degrees,
            size: self.size,
            clip: ClipRange {
                z_near: self.z_near,
                z_far: self.z_far,
            },
            keep_width: self.keep_width != 0,
            h_offset: self.h_offset,
            v_offset: self.v_offset,
        }
    }
}

/// Reads the sky.
fn sky(value: &SkyC) -> Sky {
    let atmosphere = &value.atmosphere;
    Sky {
        physical: value.physical != 0,
        haze: value.haze,
        ground: value.ground,
        atmosphere: Atmosphere {
            planet_radius: atmosphere.planet_radius,
            height: atmosphere.height,
            rayleigh: atmosphere.rayleigh,
            rayleigh_height: atmosphere.rayleigh_height,
            mie_height: atmosphere.mie_height,
            mie_anisotropy: atmosphere.mie_anisotropy,
            ozone: atmosphere.ozone,
        },
        clouds_enabled: value.clouds_enabled != 0,
        cloud_shadow: value.cloud_shadow,
    }
}

/// Reads an emitter whose effects are already read.
///
/// # Safety
///
/// The emitter's particle arrays must satisfy [`elements`] for `'a`.
unsafe fn emitter<'a>(
    value: &EmitterC,
    effects: &'a [EffectSource<'a>],
) -> Result<EmitterSource<'a>, WireError> {
    let pick = |index: i32| usize::try_from(index).ok().and_then(|at| effects.get(at));
    Ok(EmitterSource {
        owner: value.owner.into(),
        enabled: value.enabled != 0,
        suspended: value.suspended != 0,
        effect: pick(value.effect),
        sub_effect: pick(value.sub_effect),
        transform: value.transform,
        tint: value.tint,
        seed: value.seed,
        amount_ratio: value.amount_ratio,
        emitting: value.emitting != 0,
        field_state: FieldState {
            travel: value.field_state.travel,
            drift: value.field_state.drift,
            phase: value.field_state.phase,
            clock: value.field_state.clock,
        },
        elapsed: value.elapsed,
        alive: value.alive,
        // SAFETY: guaranteed by the caller.
        particles: unsafe { elements(value.particles, value.particle_count) }?,
        // SAFETY: guaranteed by the caller.
        sub_particles: unsafe { elements(value.sub_particles, value.sub_particle_count) }?,
    })
}

/// Copies `source` into the room of an output array and returns its length, or
/// the status of an array too small.
fn deliver<T: Copy>(source: &[T], room: &mut [T]) -> Result<usize, i32> {
    let Some(target) = room.get_mut(..source.len()) else {
        return Err(STATUS_CAPACITY);
    };
    target.copy_from_slice(source);
    Ok(source.len())
}

/// Reads the input, assembles the frame and writes the output.
///
/// # Safety
///
/// Every pointer of `input` with a nonzero count, and every pointer of
/// `output` with a nonzero capacity, must satisfy [`elements`] and [`room`].
unsafe fn run(world: u64, input: &FrameInputC, output: &mut FrameOutputC) -> Result<(), i32> {
    let status = |error: WireError| match error {
        WireError::Null => STATUS_NULL,
        WireError::Enum => STATUS_ENUM,
        WireError::Grid => STATUS_NULL,
    };
    // SAFETY: guaranteed by the caller.
    let lights = unsafe { elements(input.lights, input.light_count) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let grid_owners = unsafe { elements(input.grid_owners, input.grid_count) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let wire_effects = unsafe { elements(input.effects, input.effect_count) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let wire_emitters = unsafe { elements(input.emitters, input.emitter_count) }.map_err(status)?;
    let sources = lights
        .iter()
        .map(light)
        .collect::<Result<Vec<_>, _>>()
        .map_err(status)?;
    let owners: Vec<_> = grid_owners.iter().map(|owner| (*owner).into()).collect();
    let effects = wire_effects
        .iter()
        // SAFETY: guaranteed by the caller.
        .map(|value| unsafe { effect(value) })
        .collect::<Result<Vec<_>, _>>()
        .map_err(status)?;
    let emitters = wire_emitters
        .iter()
        // SAFETY: guaranteed by the caller.
        .map(|value| unsafe { emitter(value, &effects) })
        .collect::<Result<Vec<_>, _>>()
        .map_err(status)?;
    let inputs = Inputs {
        extent: Extent {
            width: input.extent_width,
            height: input.extent_height,
        },
        camera: (input.has_camera != 0).then(|| (input.camera_owner.into(), input.camera.source())),
        lights: &sources,
        sky: sky(&input.sky),
        grid_owners: &owners,
        emitters: &emitters,
        wind: input.wind,
    };
    // SAFETY: guaranteed by the caller.
    let particles = unsafe { room(output.particles, output.particle_capacity) }.map_err(status)?;
    let assembled = with_world(world, None, |entities| {
        Some(assemble(entities, &inputs, particles))
    })
    .ok_or(STATUS_WORLD)?;
    if assembled.particle_count > output.particle_capacity {
        return Err(STATUS_CAPACITY);
    }
    // SAFETY: guaranteed by the caller.
    let light_room = unsafe { room(output.lights, output.light_capacity) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let style_room = unsafe { room(output.styles, output.style_capacity) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let field_room = unsafe { room(output.fields, output.field_capacity) }.map_err(status)?;
    // SAFETY: guaranteed by the caller.
    let grid_room = unsafe { room(output.grid_active, owners.len()) }.map_err(status)?;
    output.light_count = deliver(&assembled.lights, light_room)?;
    output.style_count = deliver(&assembled.styles, style_room)?;
    output.field_count = deliver(&assembled.fields, field_room)?;
    output.particle_count = assembled.particle_count;
    for (slot, active) in grid_room.iter_mut().zip(&assembled.active_grids) {
        *slot = u8::from(*active);
    }
    output.has_camera = u32::from(assembled.camera.is_some());
    if let Some(value) = assembled.camera {
        // SAFETY: the caller guarantees `camera` is valid for a write.
        let target = unsafe { output.camera.as_mut() }.ok_or(STATUS_NULL)?;
        *target = value;
    }
    Ok(())
}

/// Assembles the render frame of a scene.
///
/// Returns zero on success, otherwise the exception class in the high byte (2
/// `std::invalid_argument`, 3 `std::length_error`, 0xFF internal) and the cause
/// in the low byte: 1 a null array, 2 an unknown enumeration, 4 an output array
/// too small, 5 an unknown entity world.
///
/// # Safety
///
/// `input` and `output` must be null or point to valid structs whose pointers
/// satisfy the conditions of the arrays they describe for the duration of the
/// call, and nothing else may touch the output arrays during it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_frame_assemble(
    world: u64,
    input: *const FrameInputC,
    output: *mut FrameOutputC,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller guarantees both pointers when they are not null.
        let (Some(input), Some(output)) = (unsafe { input.as_ref() }, unsafe { output.as_mut() })
        else {
            return STATUS_NULL;
        };
        // SAFETY: the caller guarantees the arrays the structs describe.
        match unsafe { run(world, input, output) } {
            Ok(()) => STATUS_OK,
            Err(status) => status,
        }
    }))
    .unwrap_or(STATUS_PANIC)
}
