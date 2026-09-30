#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace voxel {

inline constexpr std::uint32_t graph_color_count = 24;
inline constexpr std::uint32_t overflow_color = graph_color_count - 1;
inline constexpr std::uint32_t dynamic_color_count = graph_color_count - 4;

class ConstraintGraph final {
  public:
    void reset(std::size_t body_count);
    [[nodiscard]] std::uint32_t assign(std::uint32_t body_a,
                                       std::uint32_t body_b,
                                       bool b_is_static) noexcept;

  private:
    [[nodiscard]] bool is_free(std::uint32_t color,
                               std::uint32_t body) const noexcept;
    void take(std::uint32_t color, std::uint32_t body) noexcept;

    std::size_t words_{};
    std::vector<std::uint64_t> bits_;
};

} // namespace voxel
