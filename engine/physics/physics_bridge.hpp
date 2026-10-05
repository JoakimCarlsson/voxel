#pragma once

#include <cstddef>
#include <cstdint>
#include <exception>
#include <memory>
#include <span>
#include <stdexcept>
#include <type_traits>
#include <vector>
#include <voxel/physics_world.hpp>
#include <voxel/ray_cast.hpp>
#include <voxel/rigid_body.hpp>
#include <voxel/shape_cast.hpp>
#include <voxel/static_body.hpp>

namespace voxel {

/*
 * The boundary to the Rust physics world. A world is named by a nonzero token,
 * never a pointer, and everything it simulates stays in Rust. Every call takes
 * scalars or pointers to caller-owned structs that Rust reads or fills during
 * the call and never keeps; nothing is allocated for C++ to free. The structs
 * mirror those in `engine/rust/voxel_native/src/ffi/physics_types.rs`, and
 * where a public type already has the layout it is used directly.
 *
 * A fallible call returns a status: zero for success, otherwise the exception
 * class in the high byte (1 `std::out_of_range`, 2 `std::invalid_argument`) and
 * the cause in the low byte; classes 0xFF and above are internal failures.
 * An edit of a body writes the body's new state to its `state` argument. A call
 * that can change other bodies leaves them to `voxel_physics_collect_changed`.
 */

/** The state of a rigid body the C++ mirror reads in bulk. */
struct PhysicsRigidState {
    Transform transform;
    Quat rotation;
    Vec3 linear_velocity;
    Vec3 angular_velocity;
    float mass;
    float inverse_mass;
    Vec3 center_of_mass;
    Basis inertia;
    Basis inverse_inertia_world;
    std::uint32_t flags;
    std::uint32_t island;
    float sleep_velocity;
    float gravity_scale;
    float linear_damp;
    float angular_damp;
    Vec3 constant_force;
    Vec3 constant_torque;
};

/** Bits of PhysicsRigidState::flags. */
inline constexpr std::uint32_t rigid_flag_simulated = 1U;
inline constexpr std::uint32_t rigid_flag_can_sleep = 1U << 1U;
inline constexpr std::uint32_t rigid_flag_bullet = 1U << 2U;
inline constexpr std::uint32_t rigid_flag_sleeping = 1U << 3U;

/** The state of a static body the C++ mirror reads in bulk. */
struct PhysicsStaticState {
    Transform transform;
    Quat rotation;
    Vec3 linear_velocity;
    Vec3 angular_velocity;
    std::uint32_t flags;
};

/** Bits of PhysicsStaticState::flags. */
inline constexpr std::uint32_t static_flag_simulated = 1U;
inline constexpr std::uint32_t static_flag_kinematic = 1U << 1U;

/** PhysicsSettings with every flag as a 32-bit integer. */
struct PhysicsBridgeSettings {
    Vec3 gravity;
    float fixed_step_seconds;
    std::uint32_t substeps;
    std::uint32_t max_steps_per_frame;
    float contact_hertz;
    float contact_damping_ratio;
    float contact_push_out_speed;
    float restitution_threshold;
    float linear_slop;
    float sleep_velocity_threshold;
    float sleep_angular_velocity_threshold;
    float time_to_sleep;
    std::uint32_t sleeping_enabled;
    std::uint32_t contact_recycling_enabled;
    std::uint32_t continuous_enabled;
    std::uint32_t worker_threads;
    std::uint32_t simd_lanes;
};

/** ShapeCastHit with its flag as a 32-bit integer. */
struct PhysicsBridgeShapeCastHit {
    RigidBodyHandle rigid_body;
    StaticBodyHandle static_body;
    ShapeIndex shape;
    Vec3 position;
    Vec3 normal;
    float fraction;
    std::uint32_t initial_overlap;
};

/** PhysicsContactEvent with its phase as a 32-bit integer: 0 began, 1
 * persisted, 2 ended. */
struct PhysicsBridgeContactEvent {
    std::uint32_t phase;
    RigidBodyHandle rigid_a;
    StaticBodyHandle static_a;
    RigidBodyHandle rigid_b;
    StaticBodyHandle static_b;
    Vec3 point;
    Vec3 normal;
    float impulse;
    float closing_speed;
};

/** One shape of a rigid or a static body. */
struct ShapeRef {
    RigidBodyHandle rigid{};
    StaticBodyHandle fixed{};
    ShapeIndex shape{};

    /** @return True when the shape belongs to a static body. */
    [[nodiscard]] constexpr bool is_static() const noexcept {
        return fixed.valid();
    }
    /** @brief Compares all members for exact equality. */
    [[nodiscard]] constexpr bool
    operator==(const ShapeRef&) const noexcept = default;
};

/** Impact data for one touching manifold point, read by voxel destruction. */
struct ImpactSample {
    ShapeRef shape_a{};
    ShapeRef shape_b{};
    Vec3 point{};
    Vec3 normal{};
    float closing_speed{};
    float impulse{};
};

extern "C" {

/** How Rust tells the profiler about the worker threads and the zones of a
 * step; every callback receives `user` first. */
struct PhysicsProfileHook {
    void* user;
    /** A worker thread started and will run jobs under the index. */
    void (*worker_started)(void* user, std::uint32_t index);
    /** Opens the zone with the id on the calling thread. */
    void (*zone_begin)(void* user, std::uint32_t zone);
    /** Closes the innermost zone the calling thread opened. */
    void (*zone_end)(void* user);
};

/** @brief Creates an empty world and returns its token; zero on failure. */
std::uint64_t voxel_physics_world_create();
/** @brief Destroys a world and its bodies. */
void voxel_physics_world_destroy(std::uint64_t world);

/**
 * @brief Installs the profiler callbacks of a world, or removes them when the
 * hook is null.
 * @param world World token.
 * @param hook Callbacks; the world copies them.
 */
std::int32_t voxel_physics_set_profile_hook(std::uint64_t world,
                                            const PhysicsProfileHook* hook);

/**
 * @brief Creates a rigid body.
 * @param world World token.
 * @param handle Receives the handle.
 * @param state Receives the initial state.
 */
std::int32_t voxel_physics_create_rigid(std::uint64_t world,
                                        RigidBodyHandle* handle,
                                        PhysicsRigidState* state);
/** @brief Destroys a rigid body together with its contacts. */
std::int32_t voxel_physics_destroy_rigid(std::uint64_t world,
                                         RigidBodyHandle handle);
/** @brief Tells whether a handle refers to a live rigid body. */
std::uint32_t voxel_physics_has_rigid(std::uint64_t world,
                                      RigidBodyHandle handle);
/**
 * @brief Lists the live rigid bodies in the order the world keeps them.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_rigid_handles(std::uint64_t world,
                                        RigidBodyHandle* handles,
                                        std::size_t capacity);
/** @brief Reads the state of a rigid body. */
std::int32_t voxel_physics_rigid_state(std::uint64_t world,
                                       RigidBodyHandle handle,
                                       PhysicsRigidState* state);
/**
 * @brief Adds a box to a rigid body and wakes it.
 * @param shape The box.
 * @param state Receives the new state.
 * @param index Receives the index of the new shape.
 * @param stored Receives the box with its half extents clamped.
 */
std::int32_t voxel_physics_rigid_add_box(std::uint64_t world,
                                         RigidBodyHandle handle,
                                         const BoxShape* shape,
                                         PhysicsRigidState* state,
                                         ShapeIndex* index, BoxShape* stored);
/** @brief Removes a shape of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_remove_shape(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              ShapeIndex index,
                                              PhysicsRigidState* state);
/** @brief Removes every shape of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_clear_shapes(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              PhysicsRigidState* state);
/** @brief Sets the pose of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_set_transform(std::uint64_t world,
                                               RigidBodyHandle handle,
                                               const Transform* transform,
                                               PhysicsRigidState* state);
/** @brief Sets the position of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_set_position(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              const Vec3* position,
                                              PhysicsRigidState* state);
/** @brief Sets the orientation of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_set_rotation(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              const Quat* rotation,
                                              PhysicsRigidState* state);
/** @brief Sets the linear velocity of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_set_linear_velocity(std::uint64_t world,
                                                     RigidBodyHandle handle,
                                                     const Vec3* velocity,
                                                     PhysicsRigidState* state);
/** @brief Sets the angular velocity of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_set_angular_velocity(std::uint64_t world,
                                                      RigidBodyHandle handle,
                                                      const Vec3* velocity,
                                                      PhysicsRigidState* state);
/** @brief Overrides the mass of a rigid body; refuses a mass that is not
 * positive. */
std::int32_t voxel_physics_rigid_set_mass(std::uint64_t world,
                                          RigidBodyHandle handle,
                                          float kilograms,
                                          PhysicsRigidState* state);
/** @brief Discards the mass override of a rigid body and wakes it. */
std::int32_t voxel_physics_rigid_reset_mass_properties(
    std::uint64_t world, RigidBodyHandle handle, PhysicsRigidState* state);
/** @brief Sets the multiplier applied to gravity. */
std::int32_t voxel_physics_rigid_set_gravity_scale(std::uint64_t world,
                                                   RigidBodyHandle handle,
                                                   float scale,
                                                   PhysicsRigidState* state);
/** @brief Sets the linear damping, clamped to zero or more. */
std::int32_t voxel_physics_rigid_set_linear_damp(std::uint64_t world,
                                                 RigidBodyHandle handle,
                                                 float damp,
                                                 PhysicsRigidState* state);
/** @brief Sets the angular damping, clamped to zero or more. */
std::int32_t voxel_physics_rigid_set_angular_damp(std::uint64_t world,
                                                  RigidBodyHandle handle,
                                                  float damp,
                                                  PhysicsRigidState* state);
/** @brief Applies an impulse through the centre of mass and wakes the body. */
std::int32_t voxel_physics_rigid_apply_central_impulse(
    std::uint64_t world, RigidBodyHandle handle, const Vec3* impulse,
    PhysicsRigidState* state);
/** @brief Applies an impulse at a world position and wakes the body. */
std::int32_t voxel_physics_rigid_apply_impulse(std::uint64_t world,
                                               RigidBodyHandle handle,
                                               const Vec3* impulse,
                                               const Vec3* position,
                                               PhysicsRigidState* state);
/** @brief Applies a torque impulse and wakes the body. */
std::int32_t voxel_physics_rigid_apply_torque_impulse(std::uint64_t world,
                                                      RigidBodyHandle handle,
                                                      const Vec3* impulse,
                                                      PhysicsRigidState* state);
/** @brief Accumulates a force through the centre of mass for the next step. */
std::int32_t voxel_physics_rigid_apply_central_force(std::uint64_t world,
                                                     RigidBodyHandle handle,
                                                     const Vec3* force,
                                                     PhysicsRigidState* state);
/** @brief Accumulates a force at a world position for the next step. */
std::int32_t voxel_physics_rigid_apply_force(std::uint64_t world,
                                             RigidBodyHandle handle,
                                             const Vec3* force,
                                             const Vec3* position,
                                             PhysicsRigidState* state);
/** @brief Accumulates a torque for the next step. */
std::int32_t voxel_physics_rigid_apply_torque(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              const Vec3* torque,
                                              PhysicsRigidState* state);
/** @brief Sets a force applied every step. */
std::int32_t voxel_physics_rigid_set_constant_force(std::uint64_t world,
                                                    RigidBodyHandle handle,
                                                    const Vec3* force,
                                                    PhysicsRigidState* state);
/** @brief Sets a torque applied every step. */
std::int32_t voxel_physics_rigid_set_constant_torque(std::uint64_t world,
                                                     RigidBodyHandle handle,
                                                     const Vec3* torque,
                                                     PhysicsRigidState* state);
/** @brief Includes or excludes a rigid body from simulation. */
std::int32_t voxel_physics_rigid_set_simulated(std::uint64_t world,
                                               RigidBodyHandle handle,
                                               std::uint32_t simulated,
                                               PhysicsRigidState* state);
/** @brief Enables or disables continuous collision detection. */
std::int32_t voxel_physics_rigid_set_bullet(std::uint64_t world,
                                            RigidBodyHandle handle,
                                            std::uint32_t bullet,
                                            PhysicsRigidState* state);
/** @brief Allows or forbids a rigid body to sleep. */
std::int32_t voxel_physics_rigid_set_can_sleep(std::uint64_t world,
                                               RigidBodyHandle handle,
                                               std::uint32_t can_sleep,
                                               PhysicsRigidState* state);
/** @brief Puts a rigid body to sleep or wakes it. */
std::int32_t voxel_physics_rigid_set_sleeping(std::uint64_t world,
                                              RigidBodyHandle handle,
                                              std::uint32_t sleeping,
                                              PhysicsRigidState* state);

/**
 * @brief Creates a static body.
 * @param world World token.
 * @param handle Receives the handle.
 * @param state Receives the initial state.
 */
std::int32_t voxel_physics_create_static(std::uint64_t world,
                                         StaticBodyHandle* handle,
                                         PhysicsStaticState* state);
/** @brief Destroys a static body together with its contacts. */
std::int32_t voxel_physics_destroy_static(std::uint64_t world,
                                          StaticBodyHandle handle);
/** @brief Tells whether a handle refers to a live static body. */
std::uint32_t voxel_physics_has_static(std::uint64_t world,
                                       StaticBodyHandle handle);
/**
 * @brief Lists the live static bodies in the order the world keeps them.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_static_handles(std::uint64_t world,
                                         StaticBodyHandle* handles,
                                         std::size_t capacity);
/** @brief Reads the state of a static body. */
std::int32_t voxel_physics_static_state(std::uint64_t world,
                                        StaticBodyHandle handle,
                                        PhysicsStaticState* state);
/**
 * @brief Appends a box to a static body.
 * @param shape The box.
 * @param state Receives the new state.
 * @param index Receives the index of the new shape.
 * @param stored Receives the box with its half extents clamped.
 */
std::int32_t voxel_physics_static_add_box(std::uint64_t world,
                                          StaticBodyHandle handle,
                                          const BoxShape* shape,
                                          PhysicsStaticState* state,
                                          ShapeIndex* index, BoxShape* stored);
/** @brief Removes a shape of a static body. */
std::int32_t voxel_physics_static_remove_shape(std::uint64_t world,
                                               StaticBodyHandle handle,
                                               ShapeIndex index,
                                               PhysicsStaticState* state);
/** @brief Removes every shape of a static body. */
std::int32_t voxel_physics_static_clear_shapes(std::uint64_t world,
                                               StaticBodyHandle handle,
                                               PhysicsStaticState* state);
/** @brief Sets the pose of a static body. */
std::int32_t voxel_physics_static_set_transform(std::uint64_t world,
                                                StaticBodyHandle handle,
                                                const Transform* transform,
                                                PhysicsStaticState* state);
/** @brief Sets the position of a static body. */
std::int32_t voxel_physics_static_set_position(std::uint64_t world,
                                               StaticBodyHandle handle,
                                               const Vec3* position,
                                               PhysicsStaticState* state);
/** @brief Sets the rotation of a static body. */
std::int32_t voxel_physics_static_set_rotation(std::uint64_t world,
                                               StaticBodyHandle handle,
                                               const Quat* rotation,
                                               PhysicsStaticState* state);
/** @brief Enables or disables simulation of a static body. */
std::int32_t voxel_physics_static_set_simulated(std::uint64_t world,
                                                StaticBodyHandle handle,
                                                std::uint32_t simulated,
                                                PhysicsStaticState* state);
/** @brief Marks a static body as kinematic or not. */
std::int32_t voxel_physics_static_set_kinematic(std::uint64_t world,
                                                StaticBodyHandle handle,
                                                std::uint32_t kinematic,
                                                PhysicsStaticState* state);

/**
 * @brief Replaces the settings.
 * @param settings The new settings.
 * @param kept Receives the settings as the world keeps them, with substeps,
 * steps per frame and step length raised to their minimums.
 */
std::int32_t voxel_physics_set_settings(std::uint64_t world,
                                        const PhysicsBridgeSettings* settings,
                                        PhysicsBridgeSettings* kept);
/** @brief Reads the settings as the world keeps them. */
std::int32_t voxel_physics_settings(std::uint64_t world,
                                    PhysicsBridgeSettings* settings);
/** @brief Sets the gravity. */
std::int32_t voxel_physics_set_gravity(std::uint64_t world,
                                       const Vec3* gravity);

/**
 * @brief Casts a ray against all shapes.
 * @return One when it hit, with the closest hit written.
 */
std::uint32_t voxel_physics_ray_cast(std::uint64_t world,
                                     const RayCastQuery* query,
                                     RayCastHit* hit);
/**
 * @brief Sweeps a box through the world.
 * @return One when it hit, with the first hit written.
 */
std::uint32_t voxel_physics_shape_cast(std::uint64_t world,
                                       const ShapeCastQuery* query,
                                       PhysicsBridgeShapeCastHit* hit);
/**
 * @brief Finds the shapes overlapping a box.
 * @return The number of contacts written, at most the capacity.
 */
std::size_t voxel_physics_shape_overlap(std::uint64_t world,
                                        const ShapeOverlapQuery* query,
                                        ShapeOverlapContact* contacts,
                                        std::size_t capacity);

/** @brief Advances the simulation by one fixed step. */
std::int32_t voxel_physics_step(std::uint64_t world);
/**
 * @brief Takes the bodies whose state changed since the last call.
 * @param rigid_count Receives how many rigid bodies are waiting to be read.
 * @param static_count Receives how many static bodies are waiting to be read.
 */
std::int32_t voxel_physics_collect_changed(std::uint64_t world,
                                           std::size_t* rigid_count,
                                           std::size_t* static_count);
/**
 * @brief Copies the rigid bodies the latest collect took, with their states.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_read_changed_rigid(std::uint64_t world,
                                             RigidBodyHandle* handles,
                                             PhysicsRigidState* states,
                                             std::size_t capacity);
/**
 * @brief Copies the static bodies the latest collect took, with their states.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_read_changed_static(std::uint64_t world,
                                              StaticBodyHandle* handles,
                                              PhysicsStaticState* states,
                                              std::size_t capacity);
/**
 * @brief Copies the contact events of the last step.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_read_contact_events(std::uint64_t world,
                                              PhysicsBridgeContactEvent* events,
                                              std::size_t capacity);
/**
 * @brief Copies the impact samples of the last step.
 * @return The full count, which may exceed the capacity.
 */
std::size_t voxel_physics_read_impacts(std::uint64_t world,
                                       ImpactSample* impacts,
                                       std::size_t capacity);
/** @brief Reads the counters of the last step. */
std::int32_t voxel_physics_stats(std::uint64_t world, PhysicsStats* stats);
/** @brief Returns the number of steps run. */
std::uint64_t voxel_physics_step_index(std::uint64_t world);
}

static_assert(sizeof(PhysicsRigidState) == 228);
static_assert(offsetof(PhysicsRigidState, flags) == 180);
static_assert(offsetof(PhysicsRigidState, constant_force) == 204);
static_assert(sizeof(PhysicsStaticState) == 92);
static_assert(sizeof(PhysicsBridgeSettings) == 76);
static_assert(sizeof(PhysicsBridgeShapeCastHit) == 52);
static_assert(sizeof(PhysicsBridgeContactEvent) == 68);
static_assert(sizeof(ShapeRef) == 20);
static_assert(sizeof(ImpactSample) == 72);
static_assert(offsetof(ImpactSample, point) == 40);
static_assert(sizeof(BoxShape) == 76);
static_assert(offsetof(BoxShape, material) == 60);
static_assert(sizeof(PhysicsStats) == 48);
static_assert(sizeof(RayCastQuery) == 24);
static_assert(sizeof(RayCastHit) == 48);
static_assert(offsetof(RayCastHit, fraction) == 44);
static_assert(sizeof(ShapeCastQuery) == 92);
static_assert(offsetof(ShapeCastQuery, max_fraction) == 72);
static_assert(sizeof(ShapeOverlapQuery) == 76);
static_assert(sizeof(ShapeOverlapContact) == 48);
static_assert(offsetof(ShapeOverlapContact, depth) == 44);
static_assert(sizeof(RigidBodyHandle) == 8);
static_assert(std::is_trivially_copyable_v<RigidBodyHandle>);
static_assert(std::is_standard_layout_v<PhysicsRigidState>);

/** Gives internal code access to the contents of a physics world. */
struct PhysicsWorldInternal {
    /**
     * @brief Returns the impact samples of the last step, one per touching
     * manifold point that carried an impulse, in constraint graph order.
     * @param world World to inspect.
     * @return Samples that stay valid until the next step.
     */
    [[nodiscard]] static std::span<const ImpactSample>
    impacts(const PhysicsWorld& world) noexcept;
};

/** Gives the physics world access to the mirrors of its bodies. */
struct PhysicsBodyAccess {
    /**
     * @brief Turns a nonzero status into the exception the C++ engine threw
     * before the world moved to Rust.
     * @param status Status a bridge call returned.
     * @throws std::out_of_range For a stale handle or a shape index outside the
     * body.
     * @throws std::invalid_argument For a mass that is not positive.
     * @throws std::runtime_error For any other failure.
     */
    static void throw_if_failed(std::int32_t status);

    /**
     * @brief Ends the program when a call that cannot fail did.
     * @param status Status a bridge call returned.
     */
    static void require_success(std::int32_t status) noexcept {
        if (status != 0) {
            std::terminate();
        }
    }

    /**
     * @brief Converts an argument to the form a bridge call takes: structs by
     * address, flags as 32-bit integers, other scalars as they are.
     * @param value The argument.
     */
    template <class T>
    [[nodiscard]] static auto bridge_argument(const T& value) {
        if constexpr (std::is_class_v<T>) {
            return &value;
        } else if constexpr (std::is_same_v<T, bool>) {
            return static_cast<std::uint32_t>(value);
        } else {
            return value;
        }
    }

    /**
     * @brief Creates the mirror of a rigid body.
     * @param world World token.
     * @param handle Handle of the body.
     * @param state Its initial state.
     */
    [[nodiscard]] static std::unique_ptr<RigidBody>
    make(std::uint64_t world, RigidBodyHandle handle,
         const PhysicsRigidState& state);
    /**
     * @brief Creates the mirror of a static body.
     * @param world World token.
     * @param handle Handle of the body.
     * @param state Its initial state.
     */
    [[nodiscard]] static std::unique_ptr<StaticBody>
    make(std::uint64_t world, StaticBodyHandle handle,
         const PhysicsStaticState& state);
    /**
     * @brief Returns the handle a rigid body mirror stands for.
     * @param body Mirror to read.
     */
    [[nodiscard]] static RigidBodyHandle
    handle_of(const RigidBody& body) noexcept {
        return body.handle_;
    }
    /**
     * @brief Returns the handle a static body mirror stands for.
     * @param body Mirror to read.
     */
    [[nodiscard]] static StaticBodyHandle
    handle_of(const StaticBody& body) noexcept {
        return body.handle_;
    }
    /**
     * @brief Replaces the state a rigid body mirror holds.
     * @param body Mirror to refresh.
     * @param state State read from the world.
     */
    static void load(RigidBody& body, const PhysicsRigidState& state) noexcept;
    /**
     * @brief Replaces the state a static body mirror holds.
     * @param body Mirror to refresh.
     * @param state State read from the world.
     */
    static void load(StaticBody& body,
                     const PhysicsStaticState& state) noexcept;
    /**
     * @brief Appends a shape to the mirror of a rigid body.
     * @param body Mirror to change.
     * @param shape Shape as the world stored it.
     */
    static void append_shape(RigidBody& body, const BoxShape& shape) {
        body.shapes_.push_back(shape);
    }
    /**
     * @brief Appends a shape to the mirror of a static body.
     * @param body Mirror to change.
     * @param shape Shape as the world stored it.
     */
    static void append_shape(StaticBody& body, const BoxShape& shape) {
        body.shapes_.push_back(shape);
    }
    /**
     * @brief Removes a shape from the mirror of a body.
     * @param body Mirror to change.
     * @param index Index of the shape.
     */
    template <class Body>
    static void erase_shape(Body& body, ShapeIndex index) {
        body.shapes_.erase(body.shapes_.begin() +
                           static_cast<std::ptrdiff_t>(index));
    }
    /**
     * @brief Removes every shape from the mirror of a body.
     * @param body Mirror to change.
     */
    template <class Body> static void clear_shapes(Body& body) noexcept {
        body.shapes_.clear();
    }

    /**
     * @brief Runs a bridge call on a body that may refuse it and refreshes the
     * mirror from the state the call returns.
     * @param body Mirror of the body to edit.
     * @param call Bridge function taking the world, the handle, the arguments
     * and the state.
     * @param arguments Arguments of the call.
     * @throws std::out_of_range When the call reports a stale handle or shape
     * index.
     * @throws std::invalid_argument When the call reports a bad mass.
     */
    template <class Body, class Call, class... Arguments>
    static void edit(Body& body, Call call, const Arguments&... arguments) {
        State<Body> state{};
        throw_if_failed(call(body.world_, body.handle_,
                             bridge_argument(arguments)..., &state));
        load(body, state);
    }

    /**
     * @brief Runs a bridge call that cannot fail on a live body and refreshes
     * the mirror from the state the call returns.
     * @param body Mirror of the body to edit.
     * @param call Bridge function taking the world, the handle, the arguments
     * and the state.
     * @param arguments Arguments of the call.
     */
    template <class Body, class Call, class... Arguments>
    static void tweak(Body& body, Call call,
                      const Arguments&... arguments) noexcept {
        State<Body> state{};
        require_success(call(body.world_, body.handle_,
                             bridge_argument(arguments)..., &state));
        load(body, state);
    }

  private:
    template <class Body>
    using State = std::conditional_t<std::is_same_v<Body, RigidBody>,
                                     PhysicsRigidState, PhysicsStaticState>;
};

} // namespace voxel
