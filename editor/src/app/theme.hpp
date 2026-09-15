#pragma once

#include <cstdint>
#include <imgui.h>
#include <string>

namespace voxel::editor {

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

enum class AccentColor : std::uint8_t { Amber, Blue };

[[nodiscard]] const Palette& palette() noexcept;
[[nodiscard]] ImU32 accent_color(AccentColor accent) noexcept;
[[nodiscard]] ImVec4 to_vec4(ImU32 color) noexcept;

void apply_theme(float scale, AccentColor accent);
[[nodiscard]] std::string load_interface_font(float scale, float size_points);

} // namespace voxel::editor
