#include "app/layout.hpp"

#include <imgui_internal.h>

namespace voxel::editor {
namespace {

constexpr const char* dock_space_name = "editor_dock_space";
constexpr float left_ratio = 0.20F;
constexpr float right_ratio = 0.25F;
constexpr float bottom_ratio = 0.24F;
constexpr float assets_ratio = 0.45F;

} // namespace

ImGuiID begin_dock_space() {
    const ImGuiID dock_space = ImGui::GetID(dock_space_name);
    ImGui::DockSpaceOverViewport(dock_space, ImGui::GetMainViewport(),
                                 ImGuiDockNodeFlags_PassthruCentralNode);
    return dock_space;
}

void build_default_layout(ImGuiID dock_space) {
    ImGui::DockBuilderRemoveNode(dock_space);
    const auto node_flags = static_cast<ImGuiDockNodeFlags>(
        static_cast<int>(ImGuiDockNodeFlags_DockSpace) |
        static_cast<int>(ImGuiDockNodeFlags_PassthruCentralNode));
    ImGui::DockBuilderAddNode(dock_space, node_flags);
    ImGui::DockBuilderSetNodeSize(dock_space, ImGui::GetMainViewport()->Size);

    ImGuiID centre = dock_space;
    const ImGuiID bottom = ImGui::DockBuilderSplitNode(
        centre, ImGuiDir_Down, bottom_ratio, nullptr, &centre);
    const ImGuiID right = ImGui::DockBuilderSplitNode(
        centre, ImGuiDir_Right, right_ratio, nullptr, &centre);
    ImGuiID left = ImGui::DockBuilderSplitNode(centre, ImGuiDir_Left,
                                               left_ratio, nullptr, &centre);
    const ImGuiID left_bottom = ImGui::DockBuilderSplitNode(
        left, ImGuiDir_Down, assets_ratio, nullptr, &left);

    ImGui::DockBuilderDockWindow("Hierarchy", left);
    ImGui::DockBuilderDockWindow("Project", left_bottom);
    ImGui::DockBuilderDockWindow("Inspector", right);
    ImGui::DockBuilderDockWindow("Console", bottom);
    ImGui::DockBuilderDockWindow("Animation", bottom);
    ImGui::DockBuilderDockWindow("Profiler", bottom);
    ImGui::DockBuilderFinish(dock_space);
}

DockArea central_area(ImGuiID dock_space) {
    const ImGuiViewport* main = ImGui::GetMainViewport();
    DockArea area{main->WorkPos, main->WorkSize};
    const ImGuiDockNode* node = ImGui::DockBuilderGetCentralNode(dock_space);
    if (node != nullptr && node->Size.x > 0.0F && node->Size.y > 0.0F) {
        area.min = node->Pos;
        area.size = node->Size;
    }
    return area;
}

} // namespace voxel::editor
