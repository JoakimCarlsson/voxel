#include "fps_controller.hpp"

#include <algorithm>
#include <array>
#include <cmath>

namespace {

[[nodiscard]] voxel::Vec3 project_on_plane(voxel::Vec3 v,
                                           voxel::Vec3 normal) noexcept {
    return v - normal * dot(v, normal);
}

[[nodiscard]] float horizontal_length(voxel::Vec3 v) noexcept {
    return std::sqrt(v.x * v.x + v.z * v.z);
}

} // namespace

void FpsController::set_position(voxel::Vec3 position) noexcept {
    position_ = position;
    velocity_ = voxel::Vec3{};
    floor_body_ = voxel::RigidBodyHandle{};
    on_floor_ = false;
}

voxel::Vec3 FpsController::half_extents() const noexcept {
    return voxel::Vec3{radius, 0.5F * current_height_, radius};
}

voxel::Vec3 FpsController::eye_position() const noexcept {
    return position_ + voxel::Vec3{0.0F, current_height_ - eye_offset, 0.0F};
}

voxel::Vec3 FpsController::forward() const noexcept {
    const float cos_pitch = std::cos(pitch_);
    return voxel::Vec3{-std::sin(yaw_) * cos_pitch, std::sin(pitch_),
                       -std::cos(yaw_) * cos_pitch};
}

float FpsController::speed() const noexcept {
    return horizontal_length(velocity_);
}

void FpsController::add_look(voxel::Vec2 delta) noexcept {
    yaw_ -= delta.x * look_radians_per_pixel;
    pitch_ = std::clamp(pitch_ - delta.y * look_radians_per_pixel, -max_pitch,
                        max_pitch);
}

voxel::Vec3 FpsController::wish_direction() const noexcept {
    const voxel::Input& input = voxel::Input::get();
    const float forward_axis = input.get_axis("move_back", "move_forward");
    const float strafe_axis = input.get_axis("strafe_left", "strafe_right");
    const voxel::Vec3 flat_forward{-std::sin(yaw_), 0.0F, -std::cos(yaw_)};
    const voxel::Vec3 flat_right{std::cos(yaw_), 0.0F, -std::sin(yaw_)};
    const voxel::Vec3 wish =
        flat_forward * forward_axis + flat_right * strafe_axis;
    const float magnitude = horizontal_length(wish);
    if (magnitude <= 1e-4F) {
        return voxel::Vec3{};
    }
    return wish / magnitude;
}

bool FpsController::sweep(voxel::Scene& scene, voxel::Vec3 motion,
                          voxel::ShapeCastHit& hit) const {
    voxel::ShapeCastQuery query{};
    query.half_extents = half_extents();
    query.from.origin =
        position_ + voxel::Vec3{0.0F, 0.5F * current_height_, 0.0F};
    query.translation = motion;
    const auto result = scene.physics().shape_cast(query);
    if (!result) {
        return false;
    }
    hit = *result;
    return true;
}

void FpsController::depenetrate(voxel::Scene& scene) {
    voxel::ShapeOverlapQuery query{};
    query.half_extents = half_extents();
    std::array<voxel::ShapeOverlapContact, max_overlap_contacts> contacts{};
    const float min_depth = 0.2F * skin;

    for (std::uint32_t pass = 0; pass < max_recovery_passes; ++pass) {
        query.at.origin =
            position_ + voxel::Vec3{0.0F, 0.5F * current_height_, 0.0F};
        const std::size_t count =
            scene.physics().shape_overlap(query, contacts);
        if (count == 0) {
            return;
        }
        voxel::Vec3 recover{};
        for (std::size_t i = 0; i < count; ++i) {
            const float depth =
                contacts[i].depth + dot(contacts[i].normal, recover);
            if (depth > min_depth) {
                recover =
                    recover + contacts[i].normal * ((depth - min_depth) * 0.4F);
            }
        }
        if (dot(recover, recover) <= 0.0F) {
            return;
        }
        position_ = position_ + recover;
    }
}

void FpsController::inherit_platform(voxel::Scene& scene, float step_seconds) {
    if (!floor_body_.valid()) {
        return;
    }
    if (!scene.has_rigid_body(floor_body_)) {
        floor_body_ = voxel::RigidBodyHandle{};
        on_floor_ = false;
        return;
    }
    const voxel::RigidBody& body = scene.rigid_body(floor_body_);
    const voxel::Vec3 anchor =
        transform_point(body.transform(), floor_anchor_local_);
    const voxel::Vec3 carried = body.velocity_at_position(anchor);
    position_ = position_ + carried * step_seconds;
}

void FpsController::slide(voxel::Scene& scene, float step_seconds) {
    voxel::Vec3 motion = velocity_ * step_seconds;
    const float walkable = std::cos(voxel::radians(max_slope_degrees));
    on_floor_ = false;
    push_count_ = 0;

    for (std::uint32_t iteration = 0; iteration < max_slides; ++iteration) {
        if (dot(motion, motion) <= 0.0F) {
            break;
        }
        voxel::ShapeCastHit hit{};
        if (!sweep(scene, motion, hit)) {
            position_ = position_ + motion;
            break;
        }

        const voxel::Vec3 travelled = motion * hit.fraction;
        position_ = position_ + travelled;
        voxel::Vec3 remainder = motion - travelled;

        const float slope = dot(hit.normal, voxel::world_up);
        const bool is_floor = slope >= walkable;
        if (is_floor) {
            on_floor_ = true;
            floor_normal_ = hit.normal;
            if (hit.rigid_body.valid() &&
                scene.has_rigid_body(hit.rigid_body)) {
                floor_body_ = hit.rigid_body;
                const voxel::RigidBody& body = scene.rigid_body(hit.rigid_body);
                floor_anchor_local_ = transform_point(
                    inverse_orthonormal(body.transform()), hit.position);
            } else {
                floor_body_ = voxel::RigidBodyHandle{};
            }
        }

        if (hit.rigid_body.valid() && push_count_ < pushes_.size() &&
            scene.has_rigid_body(hit.rigid_body)) {
            pushes_[push_count_] =
                PendingPush{hit.rigid_body, hit.position, hit.normal,
                            std::fabs(dot(velocity_, hit.normal))};
            ++push_count_;
        }

        if (!is_floor && on_floor_ && step_over(scene, remainder)) {
            break;
        }

        remainder = project_on_plane(remainder, hit.normal);
        velocity_ = project_on_plane(velocity_, hit.normal);
        motion = remainder;
    }
}

bool FpsController::step_over(voxel::Scene& scene, voxel::Vec3 motion) {
    const voxel::Vec3 flat{motion.x, 0.0F, motion.z};
    if (dot(flat, flat) <= 0.0F) {
        return false;
    }
    const voxel::Vec3 entry = position_;
    const float walkable = std::cos(voxel::radians(max_slope_degrees));

    voxel::ShapeCastHit hit{};
    const voxel::Vec3 rise{0.0F, step_height, 0.0F};
    if (sweep(scene, rise, hit)) {
        return false;
    }
    position_ = position_ + rise;

    if (sweep(scene, flat, hit)) {
        position_ = entry;
        return false;
    }
    position_ = position_ + flat;

    const voxel::Vec3 drop{0.0F, -(step_height + skin), 0.0F};
    if (!sweep(scene, drop, hit) ||
        dot(hit.normal, voxel::world_up) < walkable) {
        position_ = entry;
        return false;
    }
    position_ = position_ + drop * hit.fraction;
    on_floor_ = true;
    floor_normal_ = hit.normal;
    velocity_.y = 0.0F;
    return true;
}

void FpsController::snap_to_floor(voxel::Scene& scene) {
    if (on_floor_ || velocity_.y > 0.0F) {
        return;
    }
    const voxel::Vec3 drop{0.0F, -std::max(floor_snap_length, skin), 0.0F};
    voxel::ShapeCastHit hit{};
    if (!sweep(scene, drop, hit)) {
        return;
    }
    if (dot(hit.normal, voxel::world_up) <
        std::cos(voxel::radians(max_slope_degrees))) {
        return;
    }
    position_.y += drop.y * hit.fraction;
    on_floor_ = true;
    floor_normal_ = hit.normal;
    if (hit.rigid_body.valid() && scene.has_rigid_body(hit.rigid_body)) {
        floor_body_ = hit.rigid_body;
        const voxel::RigidBody& body = scene.rigid_body(hit.rigid_body);
        floor_anchor_local_ = transform_point(
            inverse_orthonormal(body.transform()), hit.position);
    }
}

void FpsController::push_bodies(voxel::Scene& scene, float step_seconds) {
    for (std::size_t i = 0; i < push_count_; ++i) {
        const PendingPush& push = pushes_[i];
        if (!scene.has_rigid_body(push.body)) {
            continue;
        }
        const voxel::Vec3 impulse =
            -push.normal * (push.speed * push_impulse_scale * step_seconds);
        scene.rigid_body(push.body).apply_impulse(impulse, push.point);
    }
    push_count_ = 0;
}

void FpsController::step(voxel::Scene& scene, float step_seconds) {
    const voxel::Input& input = voxel::Input::get();
    crouching_ = input.is_action_pressed("crouch");

    const float wanted_height = crouching_ ? crouch_height : height;
    if (wanted_height > current_height_) {
        voxel::ShapeCastHit blocked{};
        const voxel::Vec3 grow{0.0F, wanted_height - current_height_, 0.0F};
        if (!sweep(scene, grow, blocked)) {
            current_height_ = wanted_height;
        }
    } else {
        current_height_ = wanted_height;
    }

    const voxel::Vec3 wish = wish_direction();
    const float target_speed = crouching_ ? crouch_speed
                               : input.is_action_pressed("sprint")
                                   ? sprint_speed
                                   : walk_speed;

    if (on_floor_) {
        const float drop = ground_friction * step_seconds;
        const float current = horizontal_length(velocity_);
        if (current > 0.0F) {
            const float scaled = std::max(0.0F, current - current * drop);
            velocity_.x *= current > 0.0F ? scaled / current : 0.0F;
            velocity_.z *= current > 0.0F ? scaled / current : 0.0F;
        }
    }

    const float acceleration =
        on_floor_ ? ground_acceleration : air_acceleration;
    const voxel::Vec3 wanted = wish * target_speed;
    const voxel::Vec3 difference{wanted.x - velocity_.x, 0.0F,
                                 wanted.z - velocity_.z};
    const float difference_length = horizontal_length(difference);
    if (difference_length > 1e-4F) {
        const float change =
            std::min(difference_length, acceleration * step_seconds);
        velocity_ = velocity_ + (difference / difference_length) * change;
    }

    if (on_floor_ && input.is_action_just_pressed("jump")) {
        velocity_.y = jump_speed;
        on_floor_ = false;
        floor_body_ = voxel::RigidBodyHandle{};
    }

    velocity_ = velocity_ + scene.physics().gravity() * step_seconds;

    inherit_platform(scene, step_seconds);
    depenetrate(scene);
    slide(scene, step_seconds);
    snap_to_floor(scene);
    push_bodies(scene, step_seconds);

    if (on_floor_ && velocity_.y < 0.0F) {
        velocity_.y = 0.0F;
    }
}
