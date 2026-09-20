#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

struct DebugVertex {
    Vec3 position{};
    Color color{};
};

struct DebugSegment {
    Vec3 from{};
    Vec3 to{};
};

class DebugLines final {
  public:
    void clear() noexcept;
    void reserve_lines(std::size_t count);
    void line(const DebugSegment& segment, Color color);
    void box(const Transform& transform, Vec3 half_extents, Color color);
    void bounds(const Aabb& box, Color color);
    void cross(Vec3 center, float size, Color color);
    void axes(const Transform& transform, float size);

    [[nodiscard]] std::span<const DebugVertex> vertices() const noexcept {
        return vertices_;
    }
    [[nodiscard]] std::size_t line_count() const noexcept {
        return vertices_.size() / 2;
    }
    [[nodiscard]] bool empty() const noexcept {
        return vertices_.empty();
    }

  private:
    std::vector<DebugVertex> vertices_;
};

[[nodiscard]] Color hue_color(std::uint32_t index) noexcept;

} // namespace voxel
