#pragma once

#include <cstdint>
#include <voxel/math.hpp>

namespace voxel::ui {

/** @brief An RGBA color with float components. */
struct Color4 {
    float r{1.0F};
    float g{1.0F};
    float b{1.0F};
    float a{1.0F};

    /** @brief Compares all four components. */
    [[nodiscard]] constexpr bool
    operator==(const Color4&) const noexcept = default;
};

/** @brief Returns the color with its alpha replaced. */
[[nodiscard]] constexpr Color4 with_alpha(Color4 color, float alpha) noexcept {
    return {color.r, color.g, color.b, alpha};
}

/** @brief Returns the component-wise product of two colors. */
[[nodiscard]] constexpr Color4 modulated(Color4 color, Color4 by) noexcept {
    return {color.r * by.r, color.g * by.g, color.b * by.b, color.a * by.a};
}

using TextureId = std::uint64_t;

inline constexpr TextureId no_texture = 0;

} // namespace voxel::ui
