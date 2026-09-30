#include "physics/constraint_graph.hpp"

namespace voxel {

void ConstraintGraph::reset(std::size_t body_count) {
    words_ = (body_count + 63U) / 64U;
    bits_.assign(words_ * overflow_color, 0U);
}

bool ConstraintGraph::is_free(std::uint32_t color,
                              std::uint32_t body) const noexcept {
    const std::uint64_t word = bits_[color * words_ + body / 64U];
    return (word & (std::uint64_t{1} << (body % 64U))) == 0U;
}

void ConstraintGraph::take(std::uint32_t color, std::uint32_t body) noexcept {
    bits_[color * words_ + body / 64U] |= std::uint64_t{1} << (body % 64U);
}

std::uint32_t ConstraintGraph::assign(std::uint32_t body_a,
                                      std::uint32_t body_b,
                                      bool b_is_static) noexcept {
    if (b_is_static) {
        for (std::uint32_t color = overflow_color - 1; color >= 1; --color) {
            if (is_free(color, body_a)) {
                take(color, body_a);
                return color;
            }
        }
        return overflow_color;
    }
    for (std::uint32_t color = 0; color < dynamic_color_count; ++color) {
        if (is_free(color, body_a) && is_free(color, body_b)) {
            take(color, body_a);
            take(color, body_b);
            return color;
        }
    }
    return overflow_color;
}

} // namespace voxel
