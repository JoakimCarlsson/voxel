#pragma once

#include <cstdint>
#include <imgui.h>
#include <string>

namespace voxel::editor {

/** @brief The editor's colors, packed for Dear ImGui. */
struct Palette {
    ImU32 viewport_surround{};
    ImU32 window_background{};
    ImU32 panel_background{};
    ImU32 title_bar{};
    ImU32 active_tab{};
    ImU32 input_field{};
    ImU32 input_hovered{};
    ImU32 input_active{};
    ImU32 border{};
    ImU32 text{};
    ImU32 text_secondary{};
    ImU32 text_disabled{};
    ImU32 accent{};
    ImU32 axis_x{};
    ImU32 axis_y{};
    ImU32 axis_z{};
    ImU32 warning{};
    ImU32 error{};
};

/** @brief The selectable accent colors of the interface. */
enum class AccentColor : std::uint8_t { Amber, Blue };

/** @brief Returns the active palette. */
[[nodiscard]] const Palette& palette() noexcept;
/**
 * @brief Returns the packed color of an accent choice.
 * @param accent Accent choice.
 */
[[nodiscard]] ImU32 accent_color(AccentColor accent) noexcept;
/**
 * @brief Unpacks a packed color into floating-point components.
 * @param color Packed color.
 */
[[nodiscard]] ImVec4 to_vec4(ImU32 color) noexcept;

/**
 * @brief Installs the editor style and colors into the Dear ImGui context.
 * @param scale Display scale applied to sizes.
 * @param accent Accent color to use.
 */
void apply_theme(float scale, AccentColor accent);
/**
 * @brief Loads the interface font and merges the icon font into it.
 * @param scale Display scale.
 * @param size_points Font size in points.
 * @return The path of the font file loaded, or an empty string when the
 * built-in font was used.
 */
[[nodiscard]] std::string load_interface_font(float scale, float size_points);

} // namespace voxel::editor
