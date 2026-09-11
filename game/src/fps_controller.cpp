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
    previous_position_ = position;
    previous_height_ = current_height_;
    velocity_ = voxel::Vec3{};
    floor_body_ = voxel::RigidBodyHandle{};
    on_floor_ = false;
    coyote_seconds_ = 0.0F;
    jump_buffer_seconds_ = 0.0F;
    look_this_frame_ = voxel::Vec2{};
    view_.reset();
}

voxel::Vec3 FpsController::half_extents() const noexcept {
    return voxel::Vec3{radius, 0.5F * current_height_, radius};
}

voxel::Vec3 FpsController::flat_forward() const noexcept {
    return voxel::Vec3{-std::sin(yaw_), 0.0F, -std::cos(yaw_)};
}

voxel::Vec3 FpsController::flat_right() const noexcept {
    return voxel::Vec3{std::cos(yaw_), 0.0F, -std::sin(yaw_)};
}

voxel::Vec3 FpsController::render_position(float alpha) const noexcept {
    const float t = std::clamp(alpha, 0.0F, 1.0F);
    return previous_position_ + (position_ - previous_position_) * t;
}

float FpsController::render_height(float alpha) const noexcept {
    const float t = std::clamp(alpha, 0.0F, 1.0F);
    return previous_height_ + (current_height_ - previous_height_) * t;
}

voxel::Vec3 FpsController::eye_position(float alpha) const noexcept {
    const voxel::Vec3 base =
        render_position(alpha) +
        voxel::Vec3{0.0F, render_height(alpha) - eye_offset, 0.0F};
    const voxel::Vec3 offset = view_.eye_offset();
    return base + flat_right() * offset.x + voxel::Vec3{0.0F, offset.y, 0.0F} +
           flat_forward() * offset.z;
}

voxel::Vec3 FpsController::forward() const noexcept {
    const float yaw = yaw_ + view_.yaw_radians();
    const float pitch =
        std::clamp(pitch_ + view_.pitch_radians(), -max_pitch, max_pitch);
    const float cos_pitch = std::cos(pitch);
    return voxel::Vec3{-std::sin(yaw) * cos_pitch, std::sin(pitch),
                       -std::cos(yaw) * cos_pitch};
}

void FpsController::apply_to_camera(voxel::Camera& camera, float alpha) const {
    const voxel::Vec3 eye = eye_position(alpha);
    const voxel::Vec3 ahead = forward();
    const voxel::Vec3 right = normalize(cross(ahead, voxel::world_up));
    const voxel::Vec3 up = cross(right, ahead);
    const float roll = view_.roll_radians();
    const voxel::Vec3 rolled_up = up * std::cos(roll) + right * std::sin(roll);
    camera.look_at_from(eye, eye + ahead, rolled_up);
    camera.set_fov_degrees(base_fov_degrees + view_.fov_offset_degrees());
}

void FpsController::update_view(float delta_seconds) {
    ViewSample sample{};
    sample.look_radians = look_this_frame_;
    sample.lateral_fraction = dot(velocity_, flat_right()) / walk_speed;
    sample.vertical_speed = velocity_.y;
    sample.speed_fraction = horizontal_length(velocity_) / sprint_speed;
    sample.on_floor = on_floor_;
    view_.step(sample, delta_seconds);
    look_this_frame_ = voxel::Vec2{};
}

float FpsController::speed() const noexcept {
    return horizontal_length(velocity_);
}

void FpsController::add_look(voxel::Vec2 delta) noexcept {
    const float yaw_delta = -delta.x * look_radians_per_pixel;
    const float wanted_pitch = pitch_ - delta.y * look_radians_per_pixel;
    const float clamped_pitch = std::clamp(wanted_pitch, -max_pitch, max_pitch);
    yaw_ += yaw_delta;
    look_this_frame_.x += yaw_delta;
    look_this_frame_.y += clamped_pitch - pitch_;
    pitch_ = clamped_pitch;
}

voxel::Vec3 FpsController::wish_direction() const noexcept {
    const voxel::Input& input = voxel::Input::get();
    const float forward_axis = input.get_axis("move_back", "move_forward");
    const float strafe_axis = input.get_axis("strafe_left", "strafe_right");
    const voxel::Vec3 wish =
        flat_forward() * forward_axis + flat_right() * strafe_axis;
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

float FpsController::target_speed() const noexcept {
    const voxel::Input& input = voxel::Input::get();
    if (crouching_) {
        return crouch_speed;
    }
    const bool forward_intent =
        input.get_axis("move_back", "move_forward") > 0.0F;
    if (input.is_action_pressed("sprint") && forward_intent) {
        return sprint_speed;
    }
    return walk_speed;
}

void FpsController::resolve_height(voxel::Scene& scene, float step_seconds) {
    const float wanted = crouching_ ? crouch_height : height;
    const float difference = wanted - current_height_;
    if (std::fabs(difference) < 1e-4F) {
        current_height_ = wanted;
        return;
    }
    const float blend = 1.0F - std::exp(-crouch_transition_rate * step_seconds);
    const float blended = current_height_ + difference * blend;
    if (blended > current_height_) {
        voxel::ShapeCastHit blocked{};
        const voxel::Vec3 grow{0.0F, blended - current_height_, 0.0F};
        if (sweep(scene, grow, blocked)) {
            return;
        }
    }
    current_height_ = blended;
}

void FpsController::apply_friction(float step_seconds) {
    const float speed = horizontal_length(velocity_);
    if (speed < 1e-4F) {
        velocity_.x = 0.0F;
        velocity_.z = 0.0F;
        return;
    }
    const float control = std::max(speed, stop_speed);
    const float drop = control * ground_friction * step_seconds;
    const float scale = std::max(0.0F, speed - drop) / speed;
    velocity_.x *= scale;
    velocity_.z *= scale;
}

void FpsController::accelerate(voxel::Vec3 wish, float step_seconds) {
    const voxel::Vec3 wanted = wish * target_speed();
    const voxel::Vec3 difference{wanted.x - velocity_.x, 0.0F,
                                 wanted.z - velocity_.z};
    const float difference_length = horizontal_length(difference);
    if (difference_length <= 1e-4F) {
        return;
    }
    const float change =
        std::min(difference_length, ground_acceleration * step_seconds);
    velocity_ = velocity_ + (difference / difference_length) * change;
}

void FpsController::resolve_jump(float step_seconds) {
    const voxel::Input& input = voxel::Input::get();
    coyote_seconds_ = on_floor_
                          ? coyote_time
                          : std::max(0.0F, coyote_seconds_ - step_seconds);
    jump_buffer_seconds_ =
        input.is_action_just_pressed("jump")
            ? jump_buffer_time
            : std::max(0.0F, jump_buffer_seconds_ - step_seconds);

    if (jump_buffer_seconds_ > 0.0F && coyote_seconds_ > 0.0F) {
        velocity_.y = jump_speed;
        on_floor_ = false;
        floor_body_ = voxel::RigidBodyHandle{};
        coyote_seconds_ = 0.0F;
        jump_buffer_seconds_ = 0.0F;
        view_.jump();
        return;
    }
    if (input.is_action_just_released("jump") && velocity_.y > 0.0F) {
        velocity_.y *= jump_cut_scale;
    }
}

void FpsController::step(voxel::Scene& scene, float step_seconds) {
    previous_position_ = position_;
    previous_height_ = current_height_;
    crouching_ = voxel::Input::get().is_action_pressed("crouch");
    resolve_height(scene, step_seconds);

    if (on_floor_) {
        apply_friction(step_seconds);
        accelerate(wish_direction(), step_seconds);
    }

    resolve_jump(step_seconds);

    const float gravity_scale = velocity_.y > 0.0F ? 1.0F : fall_gravity_scale;
    velocity_ =
        velocity_ + scene.physics().gravity() * gravity_scale * step_seconds;

    const bool was_on_floor = on_floor_;
    const float impact_speed = std::max(0.0F, -velocity_.y);

    inherit_platform(scene, step_seconds);
    depenetrate(scene);
    slide(scene, step_seconds);
    snap_to_floor(scene);
    push_bodies(scene, step_seconds);

    if (on_floor_ && !was_on_floor && impact_speed > landing_impact_speed) {
        view_.land(impact_speed);
    }
    if (on_floor_ && velocity_.y < 0.0F) {
        velocity_.y = 0.0F;
    }
}
