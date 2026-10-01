#include "app/theme.hpp"

#include "app/icons.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <filesystem>
#include <voxel/desktop.hpp>

namespace voxel::editor {
namespace {

bool icons_loaded = false;

/**
 * @brief Converts an sRGB channel in 0 through 255 to linear light.
 * @param channel Encoded channel value.
 */
[[nodiscard]] float to_linear(std::uint32_t channel) noexcept {
    const float encoded = static_cast<float>(channel) / 255.0F;
    if (encoded <= 0.04045F) {
        return encoded / 12.92F;
    }
    return std::pow((encoded + 0.055F) / 1.055F, 2.4F);
}

/**
 * @brief Packs a 0xRRGGBB sRGB color into an opaque color in linear space.
 * @param value Color as 0xRRGGBB.
 */
[[nodiscard]] ImU32 rgb(std::uint32_t value) noexcept {
    const auto encode = [](float linear) {
        return static_cast<std::uint32_t>(
            std::lround(std::clamp(linear, 0.0F, 1.0F) * 255.0F));
    };
    return IM_COL32(encode(to_linear((value >> 16U) & 0xFFU)),
                    encode(to_linear((value >> 8U) & 0xFFU)),
                    encode(to_linear(value & 0xFFU)), 255);
}

/**
 * @brief Replaces the alpha channel of a packed color.
 * @param color Packed color.
 * @param alpha New alpha in 0 through 255.
 */
[[nodiscard]] ImU32 with_alpha(ImU32 color, int alpha) noexcept {
    return (color & 0x00FFFFFFU) |
           (static_cast<ImU32>(alpha & 0xFF) << IM_COL32_A_SHIFT);
}

const Palette editor_palette{
    .viewport_surround = rgb(0x141416),
    .window_background = rgb(0x1B1B1E),
    .panel_background = rgb(0x212125),
    .title_bar = rgb(0x26262B),
    .active_tab = rgb(0x2E2E35),
    .input_field = rgb(0x2A2A2F),
    .input_hovered = rgb(0x32323A),
    .input_active = rgb(0x3A3A44),
    .border = rgb(0x34343C),
    .text = rgb(0xD6D6DA),
    .text_secondary = rgb(0x9A9AA2),
    .text_disabled = rgb(0x66666E),
    .accent = rgb(0xD99A4E),
    .axis_x = rgb(0xD1544F),
    .axis_y = rgb(0x7BB04A),
    .axis_z = rgb(0x4A82D1),
    .warning = rgb(0xD9A441),
    .error = rgb(0xD1544F),
};

const ImU32 accent_blue = rgb(0x5A82B8);

constexpr std::array<const char*, 6> font_candidates{
    "C:/Windows/Fonts/segoeui.ttf",
    "/System/Library/Fonts/SFNSDisplay.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
};

/**
 * @brief Sets one color slot of the active style.
 * @param slot Style color slot.
 * @param color Packed color.
 */
void set_color(ImGuiCol slot, ImU32 color) {
    ImGui::GetStyle().Colors[slot] = ImGui::ColorConvertU32ToFloat4(color);
}

} // namespace

const Palette& palette() noexcept {
    return editor_palette;
}

ImU32 accent_color(AccentColor accent) noexcept {
    return accent == AccentColor::Blue ? accent_blue : editor_palette.accent;
}

ImVec4 to_vec4(ImU32 color) noexcept {
    return ImGui::ColorConvertU32ToFloat4(color);
}

void apply_theme(float scale, AccentColor accent) {
    ImGuiStyle& style = ImGui::GetStyle();
    style = ImGuiStyle{};

    style.WindowRounding = 0.0F;
    style.ChildRounding = 0.0F;
    style.TabRounding = 0.0F;
    style.FrameRounding = 2.0F;
    style.GrabRounding = 2.0F;
    style.PopupRounding = 2.0F;
    style.ScrollbarRounding = 0.0F;

    style.WindowBorderSize = 1.0F;
    style.ChildBorderSize = 1.0F;
    style.FrameBorderSize = 1.0F;
    style.PopupBorderSize = 1.0F;
    style.TabBorderSize = 0.0F;

    style.FramePadding = ImVec2{6.0F, 3.0F};
    style.ItemSpacing = ImVec2{6.0F, 4.0F};
    style.ItemInnerSpacing = ImVec2{6.0F, 4.0F};
    style.WindowPadding = ImVec2{6.0F, 6.0F};
    style.CellPadding = ImVec2{6.0F, 3.0F};
    style.IndentSpacing = 14.0F;
    style.ScrollbarSize = 10.0F;
    style.GrabMinSize = 10.0F;
    style.WindowTitleAlign = ImVec2{0.0F, 0.5F};
    style.WindowMenuButtonPosition = ImGuiDir_None;
    style.SeparatorTextBorderSize = 1.0F;
    style.SeparatorTextPadding = ImVec2{12.0F, 2.0F};
    style.ScaleAllSizes(scale);

    const Palette& colors = editor_palette;
    const ImU32 highlight = accent_color(accent);

    set_color(ImGuiCol_Text, colors.text);
    set_color(ImGuiCol_TextDisabled, colors.text_disabled);
    set_color(ImGuiCol_WindowBg, colors.window_background);
    set_color(ImGuiCol_ChildBg, colors.panel_background);
    set_color(ImGuiCol_PopupBg, colors.panel_background);
    set_color(ImGuiCol_Border, colors.border);
    set_color(ImGuiCol_BorderShadow, with_alpha(colors.border, 0));
    set_color(ImGuiCol_FrameBg, colors.input_field);
    set_color(ImGuiCol_FrameBgHovered, colors.input_hovered);
    set_color(ImGuiCol_FrameBgActive, colors.input_active);
    set_color(ImGuiCol_TitleBg, colors.title_bar);
    set_color(ImGuiCol_TitleBgActive, colors.title_bar);
    set_color(ImGuiCol_TitleBgCollapsed, colors.title_bar);
    set_color(ImGuiCol_MenuBarBg, colors.title_bar);
    set_color(ImGuiCol_ScrollbarBg, colors.window_background);
    set_color(ImGuiCol_ScrollbarGrab, colors.input_field);
    set_color(ImGuiCol_ScrollbarGrabHovered, colors.input_hovered);
    set_color(ImGuiCol_ScrollbarGrabActive, colors.input_active);
    set_color(ImGuiCol_CheckMark, highlight);
    set_color(ImGuiCol_SliderGrab, with_alpha(highlight, 190));
    set_color(ImGuiCol_SliderGrabActive, highlight);
    set_color(ImGuiCol_Button, colors.input_field);
    set_color(ImGuiCol_ButtonHovered, colors.input_hovered);
    set_color(ImGuiCol_ButtonActive, colors.input_active);
    set_color(ImGuiCol_Header, with_alpha(highlight, 64));
    set_color(ImGuiCol_HeaderHovered, with_alpha(highlight, 96));
    set_color(ImGuiCol_HeaderActive, with_alpha(highlight, 128));
    set_color(ImGuiCol_Separator, colors.border);
    set_color(ImGuiCol_SeparatorHovered, highlight);
    set_color(ImGuiCol_SeparatorActive, highlight);
    set_color(ImGuiCol_ResizeGrip, with_alpha(colors.border, 0));
    set_color(ImGuiCol_ResizeGripHovered, with_alpha(highlight, 128));
    set_color(ImGuiCol_ResizeGripActive, highlight);
    set_color(ImGuiCol_Tab, colors.title_bar);
    set_color(ImGuiCol_TabHovered, colors.input_hovered);
    set_color(ImGuiCol_TabSelected, colors.active_tab);
    set_color(ImGuiCol_TabSelectedOverline, highlight);
    set_color(ImGuiCol_TabDimmed, colors.title_bar);
    set_color(ImGuiCol_TabDimmedSelected, colors.active_tab);
    set_color(ImGuiCol_TabDimmedSelectedOverline, with_alpha(highlight, 96));
    set_color(ImGuiCol_DockingPreview, with_alpha(highlight, 110));
    set_color(ImGuiCol_DockingEmptyBg, colors.viewport_surround);
    set_color(ImGuiCol_TableHeaderBg, colors.title_bar);
    set_color(ImGuiCol_TableBorderStrong, colors.border);
    set_color(ImGuiCol_TableBorderLight, colors.border);
    set_color(ImGuiCol_TableRowBg, with_alpha(colors.panel_background, 0));
    set_color(ImGuiCol_TableRowBgAlt, with_alpha(colors.text, 8));
    set_color(ImGuiCol_TextSelectedBg, with_alpha(highlight, 96));
    set_color(ImGuiCol_DragDropTarget, highlight);
    set_color(ImGuiCol_NavCursor, highlight);
    set_color(ImGuiCol_PlotLines, colors.text_secondary);
    set_color(ImGuiCol_PlotLinesHovered, highlight);
    set_color(ImGuiCol_PlotHistogram, highlight);
    set_color(ImGuiCol_PlotHistogramHovered, highlight);
}

namespace {

/**
 * @brief Merges the icon font into the interface font just added, so a glyph is
 * drawn by writing its code point inline with ordinary text; does nothing when
 * the font file is missing.
 * @param pixels Font size in pixels.
 */
void merge_icon_font(float pixels) {
    std::error_code failure;
    const std::filesystem::path font =
        executable_path().parent_path() / "fonts" / "lucide.ttf";
    if (!std::filesystem::exists(font, failure)) {
        return;
    }
    ImFontConfig config;
    config.MergeMode = true;
    config.GlyphMinAdvanceX = pixels;
    config.GlyphOffset = ImVec2{0.0F, std::round(pixels * 0.15F)};
    icons_loaded = ImGui::GetIO().Fonts->AddFontFromFileTTF(
                       font.string().c_str(), pixels, &config) != nullptr;
}

} // namespace

std::string load_interface_font(float scale, float size_points) {
    ImGuiIO& io = ImGui::GetIO();
    const float pixels = size_points * scale;
    for (const char* candidate : font_candidates) {
        std::error_code failure;
        if (!std::filesystem::exists(candidate, failure)) {
            continue;
        }
        if (io.Fonts->AddFontFromFileTTF(candidate, pixels) != nullptr) {
            merge_icon_font(pixels);
            return candidate;
        }
    }
    ImFontConfig config;
    config.SizePixels = pixels;
    static_cast<void>(io.Fonts->AddFontDefault(&config));
    merge_icon_font(pixels);
    return {};
}

bool icons_available() noexcept {
    return icons_loaded;
}

const char* icon(const char* glyph) noexcept {
    return icons_loaded ? glyph : "";
}

} // namespace voxel::editor
