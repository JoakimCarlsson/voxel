#pragma once

#include <imgui.h>

namespace voxel::editor {

struct DockArea {
    ImVec2 min{};
    ImVec2 size{};
};

[[nodiscard]] ImGuiID begin_dock_space();
void build_default_layout(ImGuiID dock_space);
[[nodiscard]] DockArea central_area(ImGuiID dock_space);

} // namespace voxel::editor
