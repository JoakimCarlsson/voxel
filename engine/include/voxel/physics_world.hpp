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
};

enum class DebugColorMode : std::uint8_t { State, Island };

struct PhysicsDebug {
    bool draw_colliders{};
    bool draw_bounds{};
    bool draw_contacts{};
    bool draw_contact_normals{};
    bool draw_centers_of_mass{};
    bool draw_island_bounds{};
    bool draw_sleep{};
    DebugColorMode color_mode{DebugColorMode::State};
    bool paused{};
    std::uint32_t single_steps{};
};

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
};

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

class PhysicsWorld final {
  public:
    PhysicsWorld();
    ~PhysicsWorld();

    PhysicsWorld(PhysicsWorld&&) noexcept;
    PhysicsWorld& operator=(PhysicsWorld&&) noexcept;
    PhysicsWorld(const PhysicsWorld&) = delete;
    PhysicsWorld& operator=(const PhysicsWorld&) = delete;

    [[nodiscard]] RigidBodyHandle create_rigid_body();
    [[nodiscard]] RigidBody& rigid_body(RigidBodyHandle handle);
    [[nodiscard]] const RigidBody& rigid_body(RigidBodyHandle handle) const;
    [[nodiscard]] bool has_rigid_body(RigidBodyHandle handle) const noexcept;
    void destroy_rigid_body(RigidBodyHandle handle);
    [[nodiscard]] std::span<const RigidBodyHandle>
    rigid_bodies() const noexcept;

    [[nodiscard]] StaticBodyHandle create_static_body();
    [[nodiscard]] StaticBody& static_body(StaticBodyHandle handle);
    [[nodiscard]] const StaticBody& static_body(StaticBodyHandle handle) const;
    [[nodiscard]] bool has_static_body(StaticBodyHandle handle) const noexcept;
    void destroy_static_body(StaticBodyHandle handle);
    [[nodiscard]] std::span<const StaticBodyHandle>
    static_bodies() const noexcept;

    void set_settings(const PhysicsSettings& settings) noexcept;
    [[nodiscard]] const PhysicsSettings& settings() const noexcept;
    void set_gravity(Vec3 gravity) noexcept;
    [[nodiscard]] Vec3 gravity() const noexcept;

    [[nodiscard]] PhysicsDebug& debug() noexcept;
    [[nodiscard]] const PhysicsDebug& debug() const noexcept;

    [[nodiscard]] std::optional<RayCastHit> ray_cast(const RayCastQuery& query);
    [[nodiscard]] std::optional<ShapeCastHit>
    shape_cast(const ShapeCastQuery& query);
    [[nodiscard]] std::size_t shape_overlap(const ShapeOverlapQuery& query,
                                            std::span<ShapeOverlapContact> out);

    void step();
    [[nodiscard]] std::span<const PhysicsContactEvent>
    contact_events() const noexcept;
    [[nodiscard]] const PhysicsStats& stats() const noexcept;
    [[nodiscard]] std::uint64_t step_index() const noexcept;

  private:
    friend struct PhysicsWorldInternal;

    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
