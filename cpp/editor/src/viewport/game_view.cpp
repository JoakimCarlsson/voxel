#include "viewport/game_view.hpp"

#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "run/game_launcher.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>

namespace voxel::editor {
namespace {

constexpr float toolbar_spacing = 6.0F;
constexpr float resolution_width = 13.0F;
constexpr float scale_width = 9.0F;
constexpr float line_spacing = 4.0F;

constexpr std::array<GameResolution, 7> resolutions{{
    {"Free Aspect", GameFit::Free, 0, 0},
    {"16:9 Aspect", GameFit::Aspect, 16, 9},
    {"16:10 Aspect", GameFit::Aspect, 16, 10},
    {"Full HD (1920x1080)", GameFit::Resolution, 1920, 1080},
    {"WXGA (1366x768)", GameFit::Resolution, 1366, 768},
    {"QHD (2560x1440)", GameFit::Resolution, 2560, 1440},
    {"4K UHD (3840x2160)", GameFit::Resolution, 3840, 2160},
}};

/**
 * @brief Draws two lines of text centred on a point.
 * @param list Draw list to add to.
 * @param centre Centre of the text block.
 * @param first First line, drawn in the secondary color.
 * @param second Second line, drawn in the disabled color.
 */
void centred_text(ImDrawList* list, ImVec2 centre, const char* first,
                  const char* second) {
    const ImVec2 first_size = ImGui::CalcTextSize(first);
    const ImVec2 second_size = ImGui::CalcTextSize(second);
    const float height = first_size.y + line_spacing + second_size.y;
    float top = centre.y - (height * 0.5F);
    list->AddText(ImVec2{centre.x - (first_size.x * 0.5F), top},
                  palette().text_secondary, first);
    top += first_size.y + line_spacing;
    list->AddText(ImVec2{centre.x - (second_size.x * 0.5F), top},
                  palette().text_disabled, second);
}

} // namespace

std::span<const GameResolution> game_resolutions() noexcept {
    return resolutions;
}

const GameResolution& game_resolution(int index) noexcept {
    const int last = static_cast<int>(resolutions.size()) - 1;
    return resolutions[static_cast<std::size_t>(std::clamp(index, 0, last))];
}

GameSurface fit_game_surface(ImVec2 area_min, ImVec2 area_size,
                             const GameResolution& resolution,
                             float zoom) noexcept {
    const float area_width = std::max(area_size.x, 1.0F);
    const float area_height = std::max(area_size.y, 1.0F);

    ImVec2 fitted{area_width, area_height};
    if (resolution.width > 0 && resolution.height > 0) {
        const float aspect = static_cast<float>(resolution.width) /
                             static_cast<float>(resolution.height);
        fitted.y = std::min(area_height, area_width / aspect);
        fitted.x = fitted.y * aspect;
    }
    if (resolution.fit == GameFit::Resolution) {
        const float cap =
            std::min(fitted.x / static_cast<float>(resolution.width), 1.0F);
        fitted.x = static_cast<float>(resolution.width) * cap;
        fitted.y = static_cast<float>(resolution.height) * cap;
    }

    const float wanted = std::clamp(zoom, min_game_zoom, max_game_zoom);
    ImVec2 sized{fitted.x * wanted, fitted.y * wanted};
    const float limit =
        std::min({1.0F, area_width / sized.x, area_height / sized.y});
    sized.x *= limit;
    sized.y *= limit;

    GameSurface surface;
    surface.size = ImVec2{std::max(std::floor(sized.x), 1.0F),
                          std::max(std::floor(sized.y), 1.0F)};
    surface.min =
        ImVec2{area_min.x + std::floor((area_width - surface.size.x) * 0.5F),
               area_min.y + std::floor((area_height - surface.size.y) * 0.5F)};
    surface.scale = resolution.fit == GameFit::Resolution
                        ? surface.size.x / static_cast<float>(resolution.width)
                        : wanted * limit;
    surface.visible = true;
    return surface;
}

void draw_game_toolbar(EditorContext& context, GameViewSettings& settings,
                       const GameSurface& surface) {
    const int last = static_cast<int>(resolutions.size()) - 1;
    settings.resolution = std::clamp(settings.resolution, 0, last);
    const float font = ImGui::GetFontSize();

    ImGui::SetNextItemWidth(font * resolution_width);
    if (ImGui::BeginCombo("##resolution",
                          game_resolution(settings.resolution).label)) {
        for (int index = 0; index <= last; ++index) {
            const bool selected = index == settings.resolution;
            if (ImGui::Selectable(game_resolution(index).label, selected)) {
                settings.resolution = index;
            }
            if (selected) {
                ImGui::SetItemDefaultFocus();
            }
        }
        ImGui::EndCombo();
    }

    ImGui::SameLine(0.0F, toolbar_spacing);
    ImGui::TextUnformatted("Scale");
    ImGui::SameLine(0.0F, toolbar_spacing);
    ImGui::SetNextItemWidth(font * scale_width);
    ImGui::SliderFloat("##scale", &settings.zoom, min_game_zoom, max_game_zoom,
                       "");
    ImGui::SameLine(0.0F, toolbar_spacing);
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
    ImGui::Text("%.2fx", static_cast<double>(surface.scale));
    ImGui::PopStyleColor();

    ImGui::SameLine(0.0F, toolbar_spacing * 2.0F);
    ImGui::PushStyleColor(ImGuiCol_Text,
                          to_vec4(context.launcher.running()
                                      ? palette().text_secondary
                                      : palette().text_disabled));
    if (!context.launcher.running()) {
        ImGui::TextUnformatted("Press Play to run the game here");
    } else if (context.launcher.embedded()) {
        ImGui::TextUnformatted("The game is running in this panel");
    } else {
        ImGui::TextUnformatted("The game is running in its own window");
    }
    ImGui::PopStyleColor();
}

GameSurface draw_game_view(EditorContext& context,
                           const GameViewSettings& settings, ImVec2 area_min,
                           ImVec2 area_size) {
    const GameResolution& resolution = game_resolution(settings.resolution);
    const GameSurface surface =
        fit_game_surface(area_min, area_size, resolution, settings.zoom);

    ImDrawList* list = ImGui::GetWindowDrawList();
    const ImVec2 area_max{area_min.x + area_size.x, area_min.y + area_size.y};
    list->AddRectFilled(area_min, area_max, palette().viewport_surround);

    const ImVec2 max{surface.min.x + surface.size.x,
                     surface.min.y + surface.size.y};
    list->AddRectFilled(surface.min, max, IM_COL32_BLACK);
    list->AddRect(surface.min, max, palette().border);

    const bool showing_game =
        context.launcher.running() && context.launcher.embedded();
    if (!showing_game) {
        const ImVec2 centre{(surface.min.x + max.x) * 0.5F,
                            (surface.min.y + max.y) * 0.5F};
        centred_text(list, centre, resolution.label,
                     context.launcher.running()
                         ? "The game is running in its own window"
                         : "No game running");
    }
    return surface;
}

} // namespace voxel::editor
