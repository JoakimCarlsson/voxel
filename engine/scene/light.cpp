#include <algorithm>
#include <cmath>
#include <voxel/light.hpp>

namespace voxel {

namespace {

/** Limits applied by the light setters. */
constexpr float min_range = 0.001F;
constexpr float max_range = 4096.0F;
constexpr float max_size = 100.0F;
constexpr float min_spot_angle = 0.5F;
constexpr float max_spot_angle = 89.9F;
constexpr float max_angular_size = 90.0F;
constexpr float parallel_threshold = 0.999F;

} // namespace

void Light::set_energy(float energy) noexcept {
    energy_ = std::max(energy, 0.0F);
}

void Light::set_direction(Vec3 world_direction) noexcept {
    const Vec3 direction = normalize(world_direction);
    const Vec3 up = std::fabs(dot(direction, world_up)) > parallel_threshold
                        ? Vec3{0.0F, 0.0F, 1.0F}
                        : world_up;
    transform_.basis =
        looking_at(transform_.origin, transform_.origin + direction, up).basis;
}

void Light::look_at(Vec3 target, Vec3 up) noexcept {
    transform_ = looking_at(transform_.origin, target, up);
}

void Light::look_at_from(Vec3 position, Vec3 target, Vec3 up) noexcept {
    transform_ = looking_at(position, target, up);
}

void DirectionalLight::set_angular_size(float degrees) noexcept {
    angular_size_ = std::clamp(degrees, 0.0F, max_angular_size);
}

void PointLight::set_range(float meters) noexcept {
    range_ = std::clamp(meters, min_range, max_range);
}

void PointLight::set_size(float meters) noexcept {
    size_ = std::clamp(meters, 0.0F, max_size);
}

void SpotLight::set_range(float meters) noexcept {
    range_ = std::clamp(meters, min_range, max_range);
}

void SpotLight::set_size(float meters) noexcept {
    size_ = std::clamp(meters, 0.0F, max_size);
}

void SpotLight::set_angle(float degrees) noexcept {
    angle_ = std::clamp(degrees, min_spot_angle, max_spot_angle);
}

void SpotLight::set_angle_blend(float blend) noexcept {
    angle_blend_ = std::clamp(blend, 0.0F, 1.0F);
}

} // namespace voxel
