#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/render_frame_bridge.hpp"

#include <cstddef>
#include <cstdint>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/particles.hpp>

/*
 * The boundary to the Rust render frame assembly. The caller flattens the
 * current camera, the lights, the sky, the voxel grid owners and the particle
 * emitters into the arrays below; Rust decides what the frame holds and writes
 * the camera, lights, particle styles, particles and fields into arrays the
 * caller sized. Every pointer is to memory C++ owns, read or written during
 * the call and never kept. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/frame_assembly.rs`; the output elements
 * are the RenderFrame's own.
 */

namespace voxel {

/** The current camera. */
struct FrameCamera {
    Transform transform;
    std::uint32_t orthographic;
    float fov_degrees;
    float size;
    float z_near;
    float z_far;
    std::uint32_t keep_width;
    float h_offset;
    float v_offset;
};

/** A light component; kind 0 is directional, 1 point and 2 spot, and the sky
 * mode is the SkyMode discriminant. */
struct FrameLight {
    std::uint32_t kind;
    EntityHandle owner;
    std::uint32_t enabled;
    Transform transform;
    Color color;
    float energy;
    std::uint32_t shadow;
    float range;
    float size;
    float spot_angle;
    float spot_blend;
    float angular_size;
    std::uint32_t sky_mode;
    std::uint32_t cloud_shadow;
};

/** The settings of the environment that the lights read. */
struct FrameSky {
    std::uint32_t physical;
    float haze;
    Color ground;
    Atmosphere atmosphere;
    std::uint32_t clouds_enabled;
    float cloud_shadow;
};

/** A curve of an effect. */
struct FrameCurve {
    std::uint32_t smooth;
    const ParticleCurvePoint* points;
    std::size_t count;
};

/** A gradient of an effect. */
struct FrameGradient {
    const ParticleGradientStop* stops;
    std::size_t count;
};

/** What a frame reads of a particle effect. */
struct FrameEffect {
    std::uint32_t amount;
    float lifetime;
    std::uint32_t local_coords;
    float wind_influence;
    Color color;
    RenderBridgeParticleStyle draw;
    RenderBridgeFieldSettings field;
    std::uint32_t light_enabled;
    Color light_color;
    float light_energy;
    float light_range;
    float light_size;
    float light_flicker;
    std::uint32_t light_shadow;
    std::uint32_t sub_at_collision;
    float scale_minimum;
    float scale_maximum;
    FrameCurve scale_curve;
    FrameCurve alpha_curve;
    FrameGradient color_ramp;
    FrameGradient color_initial_ramp;
};

/** A particle emitter component. */
struct FrameEmitter {
    EntityHandle owner;
    std::uint32_t enabled;
    std::uint32_t suspended;
    std::int32_t effect;
    std::int32_t sub_effect;
    Transform transform;
    Color tint;
    std::uint32_t seed;
    float amount_ratio;
    std::uint32_t emitting;
    ParticleFieldState field_state;
    float elapsed;
    std::uint32_t alive;
    const Particle* particles;
    std::size_t particle_count;
    const Particle* sub_particles;
    std::size_t sub_particle_count;
};

/** Everything a frame is assembled from. */
struct FrameInput {
    std::uint32_t extent_width;
    std::uint32_t extent_height;
    std::uint32_t has_camera;
    EntityHandle camera_owner;
    FrameCamera camera;
    const FrameLight* lights;
    std::size_t light_count;
    FrameSky sky;
    const EntityHandle* grid_owners;
    std::size_t grid_count;
    const FrameEffect* effects;
    std::size_t effect_count;
    const FrameEmitter* emitters;
    std::size_t emitter_count;
    Vec3 wind;
};

/** Where the frame is written. */
struct FrameOutput {
    std::uint32_t has_camera;
    RenderCamera* camera;
    RenderLight* lights;
    std::size_t light_capacity;
    std::size_t light_count;
    std::uint8_t* grid_active;
    RenderParticleStyle* styles;
    std::size_t style_capacity;
    std::size_t style_count;
    RenderParticle* particles;
    std::size_t particle_capacity;
    std::size_t particle_count;
    RenderParticleField* fields;
    std::size_t field_capacity;
    std::size_t field_count;
};

static_assert(sizeof(FrameCamera) == 80);
static_assert(sizeof(FrameLight) == 112);
static_assert(sizeof(FrameSky) == 64);
static_assert(sizeof(FrameCurve) == 24);
static_assert(sizeof(FrameGradient) == 16);
static_assert(sizeof(FrameEffect) == 312);
static_assert(sizeof(FrameEmitter) == 176);
static_assert(offsetof(FrameEmitter, particles) == 144);
static_assert(sizeof(Particle) == 108);
static_assert(sizeof(ParticleCurvePoint) == 8);
static_assert(sizeof(ParticleGradientStop) == 20);
static_assert(sizeof(FrameInput) == 248);
static_assert(sizeof(FrameOutput) == 120);
static_assert(sizeof(RenderCamera) == 128);
static_assert(sizeof(RenderLight) == 80);
static_assert(sizeof(RenderParticleStyle) == 48);
static_assert(sizeof(ParticleField) == 92);
static_assert(sizeof(RenderParticleImpact) == 228);
static_assert(sizeof(RenderParticleField) == 708);

extern "C" {

/**
 * @brief Assembles the render frame of a scene.
 * @param world Token of the scene's entity world, which decides what is active.
 * @param input What the frame is assembled from.
 * @param output Where the frame is written; every array has the capacity the
 * frame can fill.
 * @return Zero on success, otherwise the exception class in the high byte (2
 * `std::invalid_argument`, 3 `std::length_error`, 0xFF internal) and the cause
 * in the low byte: 1 a null array, 2 an unknown enumeration, 4 an output array
 * too small, 5 an unknown entity world.
 */
std::int32_t voxel_frame_assemble(std::uint64_t world, const FrameInput* input,
                                  FrameOutput* output);

} // extern "C"

} // namespace voxel
