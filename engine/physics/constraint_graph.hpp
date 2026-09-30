#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

inline constexpr std::uint32_t graph_color_count = 24;
inline constexpr std::uint32_t overflow_color = graph_color_count - 1;
inline constexpr std::uint32_t dynamic_color_count = graph_color_count - 4;

struct GraphBodies {
    std::uint32_t a{};
    std::uint32_t b{};
    bool b_is_static{};
};

struct GraphSlot {
    std::uint32_t color{};
    std::uint32_t local{};
};

class ConstraintGraph final {
  public:
    void reserve_bodies(std::size_t body_count);

    [[nodiscard]] GraphSlot add(std::uint32_t contact,
                                const GraphBodies& bodies);
    [[nodiscard]] std::uint32_t remove(const GraphSlot& slot,
                                       const GraphBodies& bodies);

    [[nodiscard]] std::span<const std::uint32_t>
    contacts(std::uint32_t color) const noexcept {
        return colors_[color].contacts;
    }
    [[nodiscard]] std::size_t size() const noexcept {
        return size_;
    }
    [[nodiscard]] std::uint32_t used_colors() const noexcept;

  private:
    struct Color {
        std::vector<std::uint64_t> bodies;
        std::vector<std::uint32_t> contacts;
    };

    [[nodiscard]] bool is_free(const Color& color,
                               std::uint32_t body) const noexcept;
    static void take(Color& color, std::uint32_t body) noexcept;
    static void release(Color& color, std::uint32_t body) noexcept;

    std::array<Color, graph_color_count> colors_;
    std::size_t words_{};
    std::size_t size_{};
};

} // namespace voxel
