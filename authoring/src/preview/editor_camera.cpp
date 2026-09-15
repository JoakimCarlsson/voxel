#include "preview/editor_camera.hpp"

#include <algorithm>
#include <cmath>

namespace voxel::authoring {
namespace {

constexpr float rotate_radians_per_pixel = radians(0.25F);
constexpr float pan_reference_distance = 4.0F;
constexpr float pan_pixels_per_meter = 150.0F;
constexpr float zoom_pixels_per_step = 80.0F;
constexpr float zoom_per_notch = 1.08F;
constexpr float min_distance = 0.05F;
constexpr float max_distance = 2000.0F;
constexpr float pitch_limit = 1.55F;
constexpr float base_fly_speed = 5.0F;
constexpr float min_fly_speed = 0.01F;
constexpr float max_fly_speed = 1000.0F;
constexpr float frame_margin = 1.9F;
constexpr float min_frame_distance = 0.5F;

} // namespace

Vec3 EditorCamera::offset_direction() const noexcept {
    const float cos_pitch = std::cos(pitch_);
    return Vec3{std::sin(yaw_) * cos_pitch, std::sin(pitch_),
                std::cos(yaw_) * cos_pitch};
}

void EditorCamera::scale_distance(float scale) noexcept {
    distance_ = std::clamp(distance_ * scale, min_distance, max_distance);
}

void EditorCamera::update(const CameraInput& input) {
    if (input.orbit || input.look) {
        const Vec3 eye = position();
        yaw_ -= input.pointer_delta.x * rotate_radians_per_pixel;
        pitch_ = std::clamp(
            pitch_ + (input.pointer_delta.y * rotate_radians_per_pixel),
            -pitch_limit, pitch_limit);
        if (input.look) {
            target_ = target_ + (eye - position());
        }
    }

    const Transform view = transform();
    if (input.pan) {
        const float scale =
            (distance_ / pan_reference_distance) / pan_pixels_per_meter;
        target_ = target_ - (view.basis.x * (input.pointer_delta.x * scale)) +
                  (view.basis.y * (input.pointer_delta.y * scale));
    }

    if (input.zoom_drag && input.pointer_delta.y != 0.0F) {
        const float steps = input.pointer_delta.y / zoom_pixels_per_step;
        scale_distance(steps > 0.0F ? 1.0F + steps : 1.0F / (1.0F - steps));
    }

    if (input.wheel != 0.0F) {
        const float scale = std::pow(zoom_per_notch, input.wheel);
        if (input.fly) {
            fly_speed_ =
                std::clamp(fly_speed_ * scale, min_fly_speed, max_fly_speed);
        } else {
            scale_distance(1.0F / scale);
        }
    }

    if (input.fly) {
        const float speed =
            fly_speed_ * input.fly_speed_scale * input.delta_seconds;
        const Vec3 move = (view.basis.x * input.fly_move.x) +
                          (view.basis.y * input.fly_move.y) +
                          (-view.basis.z * input.fly_move.z);
        target_ = target_ + (move * speed);
    }
}

void EditorCamera::frame(const Aabb& bounds) {
    const Vec3 extent = bounds.max - bounds.min;
    target_ = center(bounds);
    const float radius = std::max(length(extent) * 0.5F, min_frame_distance);
    distance_ = std::clamp(radius * frame_margin, min_distance, max_distance);
}

void EditorCamera::reset() {
    target_ = Vec3{0.0F, 0.75F, 0.0F};
    distance_ = 6.0F;
    yaw_ = radians(35.0F);
    pitch_ = radians(25.0F);
    fly_speed_ = base_fly_speed;
}

Transform EditorCamera::transform() const noexcept {
    return looking_at(position(), target_);
}

Vec3 EditorCamera::position() const noexcept {
    return target_ + (offset_direction() * distance_);
}

Vec3 EditorCamera::target() const noexcept {
    return target_;
}

float EditorCamera::distance() const noexcept {
    return distance_;
}

float EditorCamera::fly_speed() const noexcept {
    return fly_speed_;
}

float EditorCamera::fov_degrees() const noexcept {
    return fov_degrees_;
}

void EditorCamera::set_fov_degrees(float degrees) noexcept {
    fov_degrees_ = std::clamp(degrees, 20.0F, 110.0F);
}

} // namespace voxel::authoring
