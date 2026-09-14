#pragma once

#include <cstdint>
#include <imgui.h>
#include <span>

namespace voxel::editor {

struct EditorContext;

enum class GameFit : std::uint8_t {
    Free,
    Aspect,
    Resolution,
};

struct GameResolution {
    const char* label{};
    GameFit fit{GameFit::Free};
    int width{};
    int height{};
};

inline constexpr float min_game_zoom = 1.0F;
inline constexpr float max_game_zoom = 5.0F;

[[nodiscard]] std::span<const GameResolution> game_resolutions() noexcept;
[[nodiscard]] const GameResolution& game_resolution(int index) noexcept;

struct GameViewSettings {
    int resolution{};
    float zoom{1.0F};
};

struct GameSurface {
    ImVec2 min{};
    ImVec2 size{};
    float scale{1.0F};
    bool visible{};
};

[[nodiscard]] GameSurface fit_game_surface(ImVec2 area_min, ImVec2 area_size,
                                           const GameResolution& resolution,
                                           float zoom) noexcept;

void draw_game_toolbar(EditorContext& context, GameViewSettings& settings,
                       const GameSurface& surface);
[[nodiscard]] GameSurface draw_game_view(EditorContext& context,
                                         const GameViewSettings& settings,
                                         ImVec2 area_min, ImVec2 area_size);

} // namespace voxel::editor
