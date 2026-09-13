#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "run/game_launcher.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <imgui.h>
#include <string>
#include <utility>
#include <voxel/desktop.hpp>

namespace voxel::editor {
namespace {

struct TextPoint {
    int row{};
    int column{};

    [[nodiscard]] bool operator==(const TextPoint&) const noexcept = default;
    [[nodiscard]] bool operator<(const TextPoint& other) const noexcept {
        return row != other.row ? row < other.row : column < other.column;
    }
};

struct TextSelection {
    TextPoint anchor{};
    TextPoint head{};
    bool dragging{false};
    bool active{false};
};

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

[[nodiscard]] float prefix_width(const std::string& text, int column) {
    if (column <= 0) {
        return 0.0F;
    }
    const char* begin = text.c_str();
    return ImGui::CalcTextSize(begin, begin + column).x;
}

[[nodiscard]] int column_at(const std::string& text, float offset) {
    const auto length = static_cast<int>(text.size());
    if (offset <= 0.0F) {
        return 0;
    }
    if (prefix_width(text, length) <= offset) {
        return length;
    }
    int low = 0;
    int high = length;
    while (low < high) {
        const int middle = (low + high + 1) / 2;
        if (prefix_width(text, middle) <= offset) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    const float before = prefix_width(text, low);
    const float after = prefix_width(text, std::min(low + 1, length));
    return (offset - before) > (after - offset) ? std::min(low + 1, length)
                                                : low;
}

[[nodiscard]] std::pair<TextPoint, TextPoint>
ordered(const TextSelection& selection) {
    if (selection.head < selection.anchor) {
        return {selection.head, selection.anchor};
    }
    return {selection.anchor, selection.head};
}

[[nodiscard]] std::string selected_text(const ConsoleLog& log,
                                        const TextSelection& selection) {
    if (!selection.active) {
        return {};
    }
    const auto [first, last] = ordered(selection);
    std::string text;
    for (int row = first.row; row <= last.row; ++row) {
        if (row < 0 || static_cast<std::size_t>(row) >= log.lines().size()) {
            continue;
        }
        const std::string& line =
            log.lines()[static_cast<std::size_t>(row)].text;
        const auto length = static_cast<int>(line.size());
        const int from = row == first.row ? std::min(first.column, length) : 0;
        const int to = row == last.row ? std::min(last.column, length) : length;
        if (to > from) {
            text.append(line, static_cast<std::size_t>(from),
                        static_cast<std::size_t>(to - from));
        }
        if (row != last.row) {
            text.push_back('\n');
        }
    }
    return text;
}

[[nodiscard]] std::string all_text(const ConsoleLog& log) {
    std::string text;
    for (const LogLine& line : log.lines()) {
        text += line.text;
        text.push_back('\n');
    }
    return text;
}

void copy_selection(const ConsoleLog& log, const TextSelection& selection) {
    const std::string picked = selected_text(log, selection);
    static_cast<void>(
        set_clipboard_text(picked.empty() ? all_text(log) : picked));
}

} // namespace

void draw_console_panel(EditorContext& context) {
    static TextSelection selection;
    static std::uint64_t seen = 0;
    const ConsoleLog& log = context.console;
    const auto line_count = static_cast<int>(log.lines().size());

    if (ImGui::Button(action_label(EditorAction::ClearConsole))) {
        selection = TextSelection{};
        context.actions.request(EditorAction::ClearConsole);
    }
    ImGui::SameLine();
    if (ImGui::Button("Copy")) {
        copy_selection(log, selection);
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
    ImGui::Text("%zu lines, %zu errors", log.lines().size(), log.error_count());
    ImGui::PopStyleColor();

    if (!ImGui::BeginChild("output", ImVec2{0.0F, 0.0F},
                           ImGuiChildFlags_Borders,
                           ImGuiWindowFlags_HorizontalScrollbar)) {
        ImGui::EndChild();
        return;
    }

    const bool at_bottom = ImGui::GetScrollY() >= ImGui::GetScrollMaxY();
    const float line_height = ImGui::GetTextLineHeight();
    const ImVec2 origin = ImGui::GetCursorScreenPos();

    if (ImGui::IsWindowHovered() && line_count > 0) {
        const ImVec2 mouse = ImGui::GetMousePos();
        const int row =
            std::clamp(static_cast<int>((mouse.y - origin.y) / line_height), 0,
                       line_count - 1);
        const std::string& line =
            log.lines()[static_cast<std::size_t>(row)].text;
        const TextPoint point{row, column_at(line, mouse.x - origin.x)};
        if (ImGui::IsMouseClicked(ImGuiMouseButton_Left)) {
            selection.anchor = point;
            selection.head = point;
            selection.dragging = true;
            selection.active = true;
            ImGui::SetWindowFocus();
        } else if (selection.dragging &&
                   ImGui::IsMouseDown(ImGuiMouseButton_Left)) {
            selection.head = point;
        }
    }
    if (ImGui::IsMouseReleased(ImGuiMouseButton_Left)) {
        selection.dragging = false;
    }

    const auto [first, last] = ordered(selection);
    const ImU32 highlight = ImGui::GetColorU32(ImGuiCol_TextSelectedBg);
    ImDrawList* draw = ImGui::GetWindowDrawList();

    ImGuiListClipper clipper;
    clipper.Begin(line_count, line_height);
    while (clipper.Step()) {
        for (int row = clipper.DisplayStart; row < clipper.DisplayEnd; ++row) {
            const LogLine& line = log.lines()[static_cast<std::size_t>(row)];
            const ImVec2 position = ImGui::GetCursorScreenPos();
            if (selection.active && row >= first.row && row <= last.row) {
                const auto length = static_cast<int>(line.text.size());
                const int from =
                    row == first.row ? std::min(first.column, length) : 0;
                const int to =
                    row == last.row ? std::min(last.column, length) : length;
                const float x0 = position.x + prefix_width(line.text, from);
                const float x1 =
                    position.x + prefix_width(line.text, to) +
                    (row < last.row ? ImGui::CalcTextSize(" ").x : 0.0F);
                if (x1 > x0) {
                    draw->AddRectFilled(ImVec2{x0, position.y},
                                        ImVec2{x1, position.y + line_height},
                                        highlight);
                }
            }
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  to_vec4(level_color(line.level)));
            ImGui::TextUnformatted(line.text.c_str());
            ImGui::PopStyleColor();
        }
    }
    clipper.End();

    const bool focused = ImGui::IsWindowFocused();
    if (focused && line_count > 0 &&
        ImGui::IsKeyChordPressed(ImGuiMod_Ctrl | ImGuiKey_A)) {
        selection.active = true;
        selection.anchor = TextPoint{0, 0};
        selection.head = TextPoint{
            line_count - 1, static_cast<int>(log.lines().back().text.size())};
    }
    if (focused && ImGui::IsKeyChordPressed(ImGuiMod_Ctrl | ImGuiKey_C)) {
        copy_selection(log, selection);
    }

    if (seen != log.revision() && at_bottom) {
        seen = log.revision();
        ImGui::SetScrollHereY(1.0F);
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
