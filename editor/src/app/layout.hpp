#pragma once

#include <imgui.h>

namespace voxel::editor {

/** @brief A screen-space rectangle of the dock space. */
struct DockArea {
    ImVec2 min{};
    ImVec2 size{};
};

/** @brief Creates the dock space over the main viewport and returns its id. */
[[nodiscard]] ImGuiID begin_dock_space();
/**
 * @brief Replaces the dock space with the default arrangement of the editor
 * panels.
 * @param dock_space Id returned by begin_dock_space.
 */
void build_default_layout(ImGuiID dock_space);
/**
 * @brief Returns the rectangle left for the viewport in the central dock node,
 * or the main work area when it is not yet laid out.
 * @param dock_space Id returned by begin_dock_space.
 */
[[nodiscard]] DockArea central_area(ImGuiID dock_space);

} // namespace voxel::editor
