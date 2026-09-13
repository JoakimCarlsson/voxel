#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "run/game_launcher.hpp"

#include <cstdint>
#include <imgui.h>

namespace voxel::editor {
namespace {

[[nodiscard]] ImU32 level_color(LogLevel level) noexcept {
    switch (level) {
    case LogLevel::Info:
        return palette().text;
    case LogLevel::Success:
        return palette().axis_y;
    case LogLevel::Warning:
        return palette().warning;
    case LogLevel::Error:
        return palette().error;
    case LogLevel::Game:
        break;
    }
    return palette().text_secondary;
}

} // namespace

void draw_console_panel(EditorContext& context) {
    if (ImGui::Button(action_label(EditorAction::ClearConsole))) {
        context.actions.request(EditorAction::ClearConsole);
    }
    ImGui::SameLine();
    if (context.launcher.running()) {
        if (ImGui::Button(action_label(EditorAction::StopGame))) {
            context.actions.request(EditorAction::StopGame);
        }
    } else if (ImGui::Button(action_label(EditorAction::PlayGame))) {
        context.actions.request(EditorAction::PlayGame);
    }
    ImGui::SameLine();
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
    ImGui::Text("%zu lines, %zu errors", context.console.lines().size(),
                context.console.error_count());
    ImGui::PopStyleColor();

    static std::uint64_t seen = 0;
    const bool at_bottom = ImGui::GetScrollY() >= ImGui::GetScrollMaxY();
    if (!ImGui::BeginChild("output", ImVec2{0.0F, 0.0F},
                           ImGuiChildFlags_Borders,
                           ImGuiWindowFlags_HorizontalScrollbar)) {
        ImGui::EndChild();
        return;
    }
    ImGuiListClipper clipper;
    clipper.Begin(static_cast<int>(context.console.lines().size()));
    while (clipper.Step()) {
        for (int row = clipper.DisplayStart; row < clipper.DisplayEnd; ++row) {
            const LogLine& line =
                context.console.lines()[static_cast<std::size_t>(row)];
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  to_vec4(level_color(line.level)));
            ImGui::TextUnformatted(line.text.c_str());
            ImGui::PopStyleColor();
        }
    }
    clipper.End();
    if (seen != context.console.revision() && at_bottom) {
        seen = context.console.revision();
        ImGui::SetScrollHereY(1.0F);
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
