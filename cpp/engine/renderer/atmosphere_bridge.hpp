#pragma once

#include "renderer/atmosphere.hpp"

#include <cstddef>
#include <voxel/environment.hpp>

/**
 * The boundary to the Rust sky model in `voxel_render::atmosphere`. Vectors
 * are 3 floats; `AtmosphereParameters` and `SkyLight` have the layout of the
 * Rust structs of the same names and `Atmosphere` that of `AtmosphereC`. The
 * calls mirror `engine/rust/voxel_native/src/ffi/atmosphere.rs`.
 */
extern "C" {

/** @brief Builds sky parameters from the camera's height in metres, the haze,
 * the ground colour and the authored atmosphere. */
void voxel_atmosphere_parameters(float camera_height, float haze,
                                 const float* ground,
                                 const voxel::Atmosphere* authored,
                                 voxel::AtmosphereParameters* out);
/** @brief Converts a light's direction of travel, colour, energy and tangent
 * of its angular radius to a sky light toward the light. */
void voxel_sky_light(const float* direction, const float* color, float energy,
                     float source_radius, voxel::SkyLight* out);
/** @brief Writes the transmittance from the viewer along a direction. */
void voxel_atmosphere_transmittance(
    const voxel::AtmosphereParameters* atmosphere, const float* direction,
    float* out);
/** @brief Writes the transmittance toward a light, faded at the horizon. */
void voxel_atmosphere_sun_transmittance(
    const voxel::AtmosphereParameters* atmosphere, const voxel::SkyLight* light,
    float* out);
/** @brief Writes the sky radiance seen along a direction. */
void voxel_atmosphere_radiance(const voxel::AtmosphereParameters* atmosphere,
                               const voxel::SkyLight* lights, std::size_t count,
                               const float* direction, float* out);
/** @brief Writes the ambient radiance of the sky and the lit ground. */
void voxel_atmosphere_ambient(const voxel::AtmosphereParameters* atmosphere,
                              const voxel::SkyLight* lights, std::size_t count,
                              float* out);

} // extern "C"
