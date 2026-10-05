//! The CPU sky model calls: parameters, transmittance, radiance and ambient
//! light. Every pointer is to memory the caller owns, read or written during
//! the call and never kept. Vectors are 3 floats; the parameter and light
//! structs mirror `AtmosphereParameters` and `SkyLight` in
//! `engine/renderer/atmosphere.hpp`.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become references and slices"
)]

use std::slice;

use voxel_math::Vec3;
use voxel_render::atmosphere::{AtmosphereParameters, SkyLight};
use voxel_render::frame::{Atmosphere, Color};

use super::render_frame::AtmosphereC;

const _: () = {
    assert!(size_of::<AtmosphereParameters>() == 72);
    assert!(size_of::<SkyLight>() == 28);
};

/// Reads a vector.
///
/// # Safety
///
/// `vector` must be readable for 3 floats.
unsafe fn read(vector: *const f32) -> Vec3 {
    // SAFETY: the caller guarantees `vector` is readable for 3 floats.
    Vec3::from_array(unsafe { vector.cast::<[f32; 3]>().read() })
}

/// Writes a vector.
///
/// # Safety
///
/// `out` must be writable for 3 floats.
unsafe fn write(out: *mut f32, vector: Vec3) {
    // SAFETY: the caller guarantees `out` is writable for 3 floats.
    unsafe { out.cast::<[f32; 3]>().write(vector.to_array()) };
}

/// Builds the sky parameters from the camera's height in metres, the haze,
/// the ground colour and the authored atmosphere.
///
/// # Safety
///
/// `ground` must be readable for 3 floats, `authored` for an `Atmosphere` and
/// `out` writable for an `AtmosphereParameters`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_atmosphere_parameters(
    camera_height: f32,
    haze: f32,
    ground: *const f32,
    authored: *const AtmosphereC,
    out: *mut AtmosphereParameters,
) {
    // SAFETY: the caller guarantees the pointers are valid for their types.
    unsafe {
        let [r, g, b] = ground.cast::<[f32; 3]>().read();
        let authored = authored.read();
        let authored = Atmosphere {
            planet_radius: authored.planet_radius,
            height: authored.height,
            rayleigh: authored.rayleigh,
            rayleigh_height: authored.rayleigh_height,
            mie_height: authored.mie_height,
            mie_anisotropy: authored.mie_anisotropy,
            ozone: authored.ozone,
        };
        out.write(AtmosphereParameters::from_parts(
            camera_height,
            haze,
            Color::new(r, g, b),
            &authored,
        ));
    }
}

/// Converts a light's direction of travel, colour, energy and tangent of its
/// angular radius to a sky light with its direction toward the light.
///
/// # Safety
///
/// `direction` and `color` must be readable for 3 floats and `out` writable
/// for a `SkyLight`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_sky_light(
    direction: *const f32,
    color: *const f32,
    energy: f32,
    source_radius: f32,
    out: *mut SkyLight,
) {
    // SAFETY: the caller guarantees the pointers are valid for their types.
    unsafe {
        let tint = read(color);
        out.write(SkyLight::from_parts(
            read(direction),
            Color::new(tint.x, tint.y, tint.z),
            energy,
            source_radius,
        ));
    }
}

/// Writes the transmittance along a direction from the viewer to the top of
/// the atmosphere.
///
/// # Safety
///
/// `atmosphere` must be readable for an `AtmosphereParameters`, `direction`
/// for 3 floats and `out` writable for 3.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_atmosphere_transmittance(
    atmosphere: *const AtmosphereParameters,
    direction: *const f32,
    out: *mut f32,
) {
    // SAFETY: the caller guarantees the pointers are valid for their types.
    unsafe { write(out, (*atmosphere).transmittance(read(direction))) };
}

/// Writes the transmittance toward a light, faded as it sinks below the
/// horizon.
///
/// # Safety
///
/// `atmosphere` must be readable for an `AtmosphereParameters`, `light` for a
/// `SkyLight` and `out` writable for 3 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_atmosphere_sun_transmittance(
    atmosphere: *const AtmosphereParameters,
    light: *const SkyLight,
    out: *mut f32,
) {
    // SAFETY: the caller guarantees the pointers are valid for their types.
    unsafe { write(out, (*atmosphere).sun_transmittance(&*light)) };
}

/// Borrows the lights, which may be a null pointer when there are none.
///
/// # Safety
///
/// `lights` must be readable for `count` sky lights, or `count` must be zero.
unsafe fn lights_of<'a>(lights: *const SkyLight, count: usize) -> &'a [SkyLight] {
    if count == 0 {
        return &[];
    }
    // SAFETY: the caller guarantees `lights` is readable for `count` lights.
    unsafe { slice::from_raw_parts(lights, count) }
}

/// Writes the sky radiance seen along a direction.
///
/// # Safety
///
/// `atmosphere` must be readable for an `AtmosphereParameters`, `lights` for
/// `count` sky lights (or `count` zero), `direction` for 3 floats and `out`
/// writable for 3.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_atmosphere_radiance(
    atmosphere: *const AtmosphereParameters,
    lights: *const SkyLight,
    count: usize,
    direction: *const f32,
    out: *mut f32,
) {
    // SAFETY: the caller guarantees the pointers are valid for their counts.
    unsafe {
        let lights = lights_of(lights, count);
        write(out, (*atmosphere).radiance(lights, read(direction)));
    }
}

/// Writes the ambient radiance of the sky averaged over the sphere and the
/// lit ground.
///
/// # Safety
///
/// `atmosphere` must be readable for an `AtmosphereParameters`, `lights` for
/// `count` sky lights (or `count` zero) and `out` writable for 3 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_atmosphere_ambient(
    atmosphere: *const AtmosphereParameters,
    lights: *const SkyLight,
    count: usize,
    out: *mut f32,
) {
    // SAFETY: the caller guarantees the pointers are valid for their counts.
    unsafe {
        let lights = lights_of(lights, count);
        write(out, (*atmosphere).ambient(lights));
    }
}
