#include "orbit_controller.hpp"

#include <algorithm>
#include <cmath>

void OrbitController::set_target(voxel::Vec3 target) noexcept {
    target_ = target;
}

voxel::Vec3 OrbitController::position() const noexcept {
    const float horizontal = distance_ * std::cos(pitch_);
    return voxel::Vec3{target_.x + horizontal * std::sin(yaw_),
                       target_.y + distance_ * std::sin(pitch_),
                       target_.z + horizontal * std::cos(yaw_)};
}

void OrbitController::add_orbit(voxel::Vec2 delta) noexcept {
    yaw_ -= delta.x * radians_per_pixel;
    pitch_ =
        std::clamp(pitch_ - delta.y * radians_per_pixel, min_pitch, max_pitch);
}

void OrbitController::add_pan(voxel::Vec2 delta,
                              const voxel::Camera& camera) noexcept {
    const float scale = distance_ * pan_meters_per_pixel;
    target_ = target_ - camera.right() * (delta.x * scale) +
              camera.up() * (delta.y * scale);
}

void OrbitController::add_zoom(float wheel) noexcept {
    if (wheel == 0.0F) {
        return;
    }
    distance_ = std::clamp(distance_ * std::exp(-wheel * zoom_rate),
                           min_distance, max_distance);
}

void OrbitController::update(const voxel::Camera& camera) {
    const voxel::Input& input = voxel::Input::get();
    if (input.is_action_pressed("pan_camera")) {
        add_pan(input.mouse_delta(), camera);
    }
    if (input.is_action_pressed("orbit_camera")) {
        add_orbit(input.mouse_delta());
    }
    add_zoom(input.mouse_wheel().y);
}

void OrbitController::apply_to_camera(voxel::Camera& camera) const {
    camera.look_at_from(position(), target_, voxel::world_up);
    camera.set_fov_degrees(base_fov_degrees);
}
