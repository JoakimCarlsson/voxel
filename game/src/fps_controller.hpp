#pragma once

#include "view_feel.hpp"

#include <voxel/engine.hpp>

class FpsController final {
  public:
    void set_position(voxel::Vec3 position) noexcept;
    [[nodiscard]] voxel::Vec3 position() const noexcept {
        return position_;
    }
    [[nodiscard]] voxel::Vec3 eye_position(float alpha = 1.0F) const noexcept;
    [[nodiscard]] voxel::Vec3 forward() const noexcept;

    void add_look(voxel::Vec2 delta) noexcept;
    void step(voxel::Scene& scene, float step_seconds);
    void update_view(float delta_seconds);
    void apply_to_camera(voxel::Camera& camera, float alpha = 1.0F) const;

    [[nodiscard]] bool on_floor() const noexcept {
        return on_floor_;
    }
    [[nodiscard]] float speed() const noexcept;

    static constexpr float height = 1.8F;
    static constexpr float radius = 0.3F;
    static constexpr float crouch_height = 1.0F;
    static constexpr float eye_offset = 0.15F;
    static constexpr float base_fov_degrees = 92.0F;

  private:
    [[nodiscard]] voxel::Vec3 half_extents() const noexcept;
    [[nodiscard]] voxel::Vec3 render_position(float alpha) const noexcept;
    [[nodiscard]] float render_height(float alpha) const noexcept;
    [[nodiscard]] voxel::Vec3 flat_forward() const noexcept;
    [[nodiscard]] voxel::Vec3 flat_right() const noexcept;
    [[nodiscard]] voxel::Vec3 wish_direction() const noexcept;
    [[nodiscard]] float target_speed() const noexcept;
    void resolve_height(voxel::Scene& scene, float step_seconds);
    void apply_friction(float step_seconds);
    void accelerate(voxel::Vec3 wish, float step_seconds);
    void resolve_jump(float step_seconds);
    void depenetrate(voxel::Scene& scene);
    void inherit_platform(voxel::Scene& scene, float step_seconds);
    void slide(voxel::Scene& scene, float step_seconds);
    bool step_over(voxel::Scene& scene, voxel::Vec3 motion);
    void snap_to_floor(voxel::Scene& scene);
    void push_bodies(voxel::Scene& scene, float step_seconds);
    [[nodiscard]] bool sweep(voxel::Scene& scene, voxel::Vec3 motion,
                             voxel::ShapeCastHit& hit) const;

    voxel::Vec3 position_{};
    voxel::Vec3 previous_position_{};
    voxel::Vec3 velocity_{};
    float yaw_{};
    float pitch_{};
    float current_height_{height};
    float previous_height_{height};
    bool on_floor_{};
    bool crouching_{};
    voxel::Vec3 floor_normal_{voxel::world_up};
    voxel::RigidBodyHandle floor_body_{};
    voxel::Vec3 floor_anchor_local_{};

    ViewFeel view_{};
    voxel::Vec2 look_this_frame_{};
    float coyote_seconds_{};
    float jump_buffer_seconds_{};

    struct PendingPush {
        voxel::RigidBodyHandle body{};
        voxel::Vec3 point{};
        voxel::Vec3 normal{};
        float speed{};
    };
    static constexpr std::size_t max_pushes = 4;
    std::array<PendingPush, max_pushes> pushes_{};
    std::size_t push_count_{};

    static constexpr float walk_speed = 5.2F;
    static constexpr float sprint_speed = 8.6F;
    static constexpr float crouch_speed = 2.4F;
    static constexpr float ground_acceleration = 95.0F;
    static constexpr float ground_friction = 9.5F;
    static constexpr float stop_speed = 2.6F;
    static constexpr float jump_speed = 6.4F;
    static constexpr float jump_cut_scale = 0.42F;
    static constexpr float fall_gravity_scale = 1.55F;
    static constexpr float coyote_time = 0.11F;
    static constexpr float jump_buffer_time = 0.14F;
    static constexpr float crouch_transition_rate = 14.0F;
    static constexpr float landing_impact_speed = 2.0F;
    static constexpr float max_slope_degrees = 46.0F;
    static constexpr float step_height = 0.25F;
    static constexpr float floor_snap_length = 0.2F;
    static constexpr float skin = 0.005F;
    static constexpr float push_impulse_scale = 8.0F;
    static constexpr float look_radians_per_pixel = 0.0022F;
    static constexpr float max_pitch = 1.55F;
    static constexpr std::uint32_t max_slides = 4;
    static constexpr std::uint32_t max_recovery_passes = 4;
    static constexpr std::size_t max_overlap_contacts = 8;
};
