#pragma once

#include <cstdint>
#include <imgui.h>
#include <span>

namespace voxel::editor {

struct EditorContext;

/** @brief How the Game panel sizes the game surface: to the whole area, to an
 * aspect ratio, or to a fixed pixel resolution. */
enum class GameFit : std::uint8_t {
    Free,
    Aspect,
    Resolution,
};

/** @brief A selectable game surface preset: label, fit mode and its width and
 * height (an aspect ratio for GameFit::Aspect). */
struct GameResolution {
    const char* label{};
    GameFit fit{GameFit::Free};
    int width{};
    int height{};
};

inline constexpr float min_game_zoom = 1.0F;
inline constexpr float max_game_zoom = 5.0F;

/** @brief Returns every selectable resolution preset. */
[[nodiscard]] std::span<const GameResolution> game_resolutions() noexcept;
/**
 * @brief Returns a preset by index, clamped to the valid range.
 * @param index Preset index.
 */
[[nodiscard]] const GameResolution& game_resolution(int index) noexcept;

/** @brief The Game panel's chosen resolution preset and zoom. */
struct GameViewSettings {
    int resolution{};
    float zoom{1.0F};
};

/** @brief Where the game is shown on screen: its rectangle, scale relative to
 * the preset and whether it is visible. */
struct GameSurface {
    ImVec2 min{};
    ImVec2 size{};
    float scale{1.0F};
    bool visible{};
};

/**
 * @brief Computes the centred surface of a preset inside an area, shrinking it
 * to fit and capping fixed resolutions at their native size.
 * @param area_min Top-left of the available area in screen pixels.
 * @param area_size Size of the available area.
 * @param resolution Preset to fit.
 * @param zoom Requested zoom, clamped to the allowed range.
 */
[[nodiscard]] GameSurface fit_game_surface(ImVec2 area_min, ImVec2 area_size,
                                           const GameResolution& resolution,
                                           float zoom) noexcept;

/**
 * @brief Draws the resolution picker, the scale slider and the game status
 * text.
 * @param context Editor state.
 * @param settings Settings edited by the controls.
 * @param surface Current surface, for the scale readout.
 */
void draw_game_toolbar(EditorContext& context, GameViewSettings& settings,
                       const GameSurface& surface);
/**
 * @brief Draws the surround and the game rectangle, with a placeholder when the
 * game is not embedded.
 * @param context Editor state.
 * @param settings Resolution and zoom to use.
 * @param area_min Top-left of the available area in screen pixels.
 * @param area_size Size of the available area.
 * @return The surface where the game window belongs.
 */
[[nodiscard]] GameSurface draw_game_view(EditorContext& context,
                                         const GameViewSettings& settings,
                                         ImVec2 area_min, ImVec2 area_size);

} // namespace voxel::editor
