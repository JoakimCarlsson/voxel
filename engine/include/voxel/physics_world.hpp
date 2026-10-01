#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <span>
#include <voxel/engine_events.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/ray_cast.hpp>
#include <voxel/rigid_body.hpp>
#include <voxel/shape_cast.hpp>
#include <voxel/static_body.hpp>

namespace voxel {

/**
 * Tunable parameters of the fixed-step simulation.
 */
struct PhysicsSettings {
    Vec3 gravity{0.0F, -9.81F, 0.0F};
    float fixed_step_seconds{1.0F / 60.0F};
    std::uint32_t substeps{4};
    std::uint32_t max_steps_per_frame{4};
    float contact_hertz{30.0F};
    float contact_damping_ratio{10.0F};
    float contact_push_out_speed{3.0F};
    float restitution_threshold{1.0F};
    float linear_slop{0.005F};
    float sleep_velocity_threshold{0.05F};
    float sleep_angular_velocity_threshold{0.05F};
    float time_to_sleep{0.5F};
    bool sleeping_enabled{true};
    bool contact_recycling_enabled{true};
    bool continuous_enabled{true};
    std::uint32_t worker_threads{0};
    std::uint32_t simd_lanes{0};
};

/**
 * Pause and single-step controls.
 */
struct PhysicsDebug {
    bool paused{};
    std::uint32_t single_steps{};
};

/**
 * Counters describing the most recent step.
 */
struct PhysicsStats {
    std::uint32_t awake_bodies{};
    std::uint32_t sleeping_bodies{};
    std::uint32_t inactive_bodies{};
    std::uint32_t static_bodies{};
    std::uint32_t broad_phase_pairs{};
    std::uint32_t touching_contacts{};
    std::uint32_t contact_points{};
    std::uint32_t islands{};
    std::uint32_t recycled_contacts{};
    std::uint32_t contact_colors{};
    std::uint32_t solver_lanes{};
    std::uint32_t overflow_contacts{};
};

/**
 * A contact beginning or ending between two bodies.
 */
struct PhysicsContactEvent {
    ContactPhase phase{ContactPhase::Began};
    RigidBodyHandle rigid_a{};
    StaticBodyHandle static_a{};
    RigidBodyHandle rigid_b{};
    StaticBodyHandle static_b{};
    Vec3 point{};
    Vec3 normal{};
    float impulse{};
    float closing_speed{};
};

/**
 * Owns rigid and static bodies and steps them deterministically.
 */
class PhysicsWorld final {
  public:
    /**
     * @brief Creates an empty world with default settings.
     */
    PhysicsWorld();
    /**
     * @brief Destroys the world and its bodies.
     */
    ~PhysicsWorld();

    /**
     * @brief Move-constructs a world; handles remain valid.
     */
    PhysicsWorld(PhysicsWorld&&) noexcept;
    /**
     * @brief Move-assigns a world, replacing this one.
     */
    PhysicsWorld& operator=(PhysicsWorld&&) noexcept;
    PhysicsWorld(const PhysicsWorld&) = delete;
    PhysicsWorld& operator=(const PhysicsWorld&) = delete;

    /**
     * @brief Creates a rigid body and returns its handle.
     */
    [[nodiscard]] RigidBodyHandle create_rigid_body();
    /**
     * @brief Returns a rigid body.
     * @param handle Handle of a live body.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] RigidBody& rigid_body(RigidBodyHandle handle);
    /**
     * @brief Returns a rigid body.
     * @param handle Handle of a live body.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] const RigidBody& rigid_body(RigidBodyHandle handle) const;
    /**
     * @brief Reports whether a handle refers to a live rigid body.
     * @param handle Handle to test.
     */
    [[nodiscard]] bool has_rigid_body(RigidBodyHandle handle) const noexcept;
    /**
     * @brief Destroys a rigid body and its contacts.
     * @param handle Handle of a live body.
     * @throws std::out_of_range If the handle is not live.
     */
    void destroy_rigid_body(RigidBodyHandle handle);
    /**
     * @brief Returns the handles of all live rigid bodies in handle order.
     */
    [[nodiscard]] std::span<const RigidBodyHandle>
    rigid_bodies() const noexcept;

    /**
     * @brief Creates a static body and returns its handle.
     */
    [[nodiscard]] StaticBodyHandle create_static_body();
    /**
     * @brief Returns a static body.
     * @param handle Handle of a live body.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] StaticBody& static_body(StaticBodyHandle handle);
    /**
     * @brief Returns a static body.
     * @param handle Handle of a live body.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] const StaticBody& static_body(StaticBodyHandle handle) const;
    /**
     * @brief Reports whether a handle refers to a live static body.
     * @param handle Handle to test.
     */
    [[nodiscard]] bool has_static_body(StaticBodyHandle handle) const noexcept;
    /**
     * @brief Destroys a static body and its contacts.
     * @param handle Handle of the body.
     */
    void destroy_static_body(StaticBodyHandle handle);
    /**
     * @brief Returns the handles of all live static bodies in handle order.
     */
    [[nodiscard]] std::span<const StaticBodyHandle>
    static_bodies() const noexcept;

    /**
     * @brief Replaces the settings, raising substeps, steps per frame and step
     * length to their minimums.
     * @param settings New settings.
     */
    void set_settings(const PhysicsSettings& settings) noexcept;
    /**
     * @brief Returns the current settings.
     */
    [[nodiscard]] const PhysicsSettings& settings() const noexcept;
    /**
     * @brief Sets the gravity vector.
     * @param gravity Acceleration in meters per second squared.
     */
    void set_gravity(Vec3 gravity) noexcept;
    /**
     * @brief Returns the gravity vector.
     */
    [[nodiscard]] Vec3 gravity() const noexcept;

    /**
     * @brief Returns the mutable debug controls.
     */
    [[nodiscard]] PhysicsDebug& debug() noexcept;
    /**
     * @brief Returns the debug controls.
     */
    [[nodiscard]] const PhysicsDebug& debug() const noexcept;

    /**
     * @brief Casts a ray against all shapes.
     * @param query Origin and translation of the ray.
     * @return The closest hit, or nothing on a miss or non-finite or
     * zero-length input.
     */
    [[nodiscard]] std::optional<RayCastHit> ray_cast(const RayCastQuery& query);
    /**
     * @brief Sweeps a box through the world.
     * @param query Box, start pose and translation.
     * @return The first hit, or nothing on a miss or invalid input.
     */
    [[nodiscard]] std::optional<ShapeCastHit>
    shape_cast(const ShapeCastQuery& query);
    /**
     * @brief Finds shapes overlapping a box.
     * @param query Box and pose to test.
     * @param out Receives the contacts found, up to its size.
     * @return Number of contacts written; 0 on invalid input or empty output.
     */
    [[nodiscard]] std::size_t shape_overlap(const ShapeOverlapQuery& query,
                                            std::span<ShapeOverlapContact> out);

    /**
     * @brief Advances the simulation by one fixed step.
     */
    void step();
    /**
     * @brief Returns the contact events produced by the last step.
     */
    [[nodiscard]] std::span<const PhysicsContactEvent>
    contact_events() const noexcept;
    /**
     * @brief Returns the counters of the last step.
     */
    [[nodiscard]] const PhysicsStats& stats() const noexcept;
    /**
     * @brief Returns the number of steps taken so far.
     */
    [[nodiscard]] std::uint64_t step_index() const noexcept;

  private:
    friend struct PhysicsWorldInternal;

    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
