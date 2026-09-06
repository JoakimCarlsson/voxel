#include "core/debug_lines.hpp"

#include <array>
#include <cmath>

namespace voxel {

namespace {

constexpr float golden_ratio_conjugate = 0.618033988F;
constexpr float hue_saturation = 0.75F;
constexpr float hue_value = 0.95F;

[[nodiscard]] Color from_hue(float hue) noexcept {
    const float sector = hue * 6.0F;
    const auto index = static_cast<int>(sector) % 6;
    const float fraction = sector - std::floor(sector);
    const float p = hue_value * (1.0F - hue_saturation);
    const float q = hue_value * (1.0F - hue_saturation * fraction);
    const float t = hue_value * (1.0F - hue_saturation * (1.0F - fraction));
    switch (index) {
    case 0:
        return Color{hue_value, t, p};
    case 1:
        return Color{q, hue_value, p};
    case 2:
        return Color{p, hue_value, t};
    case 3:
        return Color{p, q, hue_value};
    case 4:
        return Color{t, p, hue_value};
    default:
        return Color{hue_value, p, q};
    }
}

} // namespace

void DebugLines::clear() noexcept {
    vertices_.clear();
}

void DebugLines::reserve_lines(std::size_t count) {
    vertices_.reserve(count * 2);
}

void DebugLines::line(const DebugSegment& segment, Color color) {
    vertices_.push_back(DebugVertex{segment.from, color});
    vertices_.push_back(DebugVertex{segment.to, color});
}

void DebugLines::box(const Transform& transform, Vec3 half_extents,
                     Color color) {
    std::array<Vec3, 8> corners{};
    for (std::size_t i = 0; i < corners.size(); ++i) {
        const Vec3 local{(i & 1U) != 0U ? half_extents.x : -half_extents.x,
                         (i & 2U) != 0U ? half_extents.y : -half_extents.y,
                         (i & 4U) != 0U ? half_extents.z : -half_extents.z};
        corners[i] = transform_point(transform, local);
    }
    for (std::size_t i = 0; i < corners.size(); ++i) {
        for (const std::size_t bit : {1U, 2U, 4U}) {
            if ((i & bit) == 0U) {
                line(DebugSegment{corners[i], corners[i | bit]}, color);
            }
        }
    }
}

void DebugLines::bounds(const Aabb& box, Color color) {
    const Vec3 half = (box.max - box.min) * 0.5F;
    this->box(Transform{Basis{}, center(box)}, half, color);
}

void DebugLines::cross(Vec3 center, float size, Color color) {
    line(DebugSegment{center - Vec3{size, 0.0F, 0.0F},
                      center + Vec3{size, 0.0F, 0.0F}},
         color);
    line(DebugSegment{center - Vec3{0.0F, size, 0.0F},
                      center + Vec3{0.0F, size, 0.0F}},
         color);
    line(DebugSegment{center - Vec3{0.0F, 0.0F, size},
                      center + Vec3{0.0F, 0.0F, size}},
         color);
}

void DebugLines::axes(const Transform& transform, float size) {
    const Vec3 origin = transform.origin;
    line(DebugSegment{origin, origin + transform.basis.x * size},
         Color{1.0F, 0.25F, 0.25F});
    line(DebugSegment{origin, origin + transform.basis.y * size},
         Color{0.25F, 1.0F, 0.25F});
    line(DebugSegment{origin, origin + transform.basis.z * size},
         Color{0.35F, 0.45F, 1.0F});
}

Color hue_color(std::uint32_t index) noexcept {
    const float hue =
        std::fmod(static_cast<float>(index + 1) * golden_ratio_conjugate, 1.0F);
    return from_hue(hue);
}

} // namespace voxel
