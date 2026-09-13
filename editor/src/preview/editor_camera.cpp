#include "preview/editor_camera.hpp"

#include <algorithm>
#include <cmath>

namespace voxel::editor {
namespace {

constexpr float orbit_radians_per_pixel = 0.006F;
constexpr float pan_meters_per_pixel = 0.0022F;
constexpr float zoom_per_notch = 0.12F;
constexpr float min_distance = 0.05F;
constexpr float max_distance = 2000.0F;
constexpr float pitch_limit = 1.55F;
constexpr float fly_meters_per_second = 6.0F;
constexpr float frame_margin = 1.9F;
constexpr float min_frame_distance = 0.5F;

} // namespace

Vec3 EditorCamera::offset_direction() const noexcept {
    const float cos_pitch = std::cos(pitch_);
    return Vec3{std::sin(yaw_) * cos_pitch, std::sin(pitch_),
                std::cos(yaw_) * cos_pitch};
}

void EditorCamera::update(const CameraInput& input) {
    if (input.orbit) {
        yaw_ -= input.pointer_delta.x * orbit_radians_per_pixel;
        pitch_ = std::clamp(
            pitch_ + (input.pointer_delta.y * orbit_radians_per_pixel),
            -pitch_limit, pitch_limit);
    }

    const Transform view = transform();
    if (input.pan) {
        const float scale = pan_meters_per_pixel * distance_;
        target_ = target_ - (view.basis.x * (input.pointer_delta.x * scale)) +
                  (view.basis.y * (input.pointer_delta.y * scale));
    }

    if (input.wheel != 0.0F) {
        distance_ =
            std::clamp(distance_ * std::exp(-input.wheel * zoom_per_notch),
                       min_distance, max_distance);
    }

    if (input.fly) {
        const float speed =
            fly_meters_per_second * input.fly_speed_scale * input.delta_seconds;
        const Vec3 move = (view.basis.x * input.fly_move.x) +
                          (world_up * input.fly_move.y) +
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

float EditorCamera::fov_degrees() const noexcept {
    return fov_degrees_;
}

void EditorCamera::set_fov_degrees(float degrees) noexcept {
    fov_degrees_ = std::clamp(degrees, 20.0F, 110.0F);
}

} // namespace voxel::editor
