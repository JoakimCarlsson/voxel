#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "run/game_launcher.hpp"
#include "run/project_builder.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <imgui.h>
#include <string>
#include <utility>
#include <voxel/desktop.hpp>

namespace voxel::editor {
namespace {

/** A position in the console text, as a log line index and a byte column. */
struct TextPoint {
    int row{};
    int column{};

    /** @brief Tells whether two points are the same row and column. */
    [[nodiscard]] bool operator==(const TextPoint&) const noexcept = default;
    /**
     * @brief Orders points by row, then by column.
     * @param other Point compared against.
     * @return True when this point comes before `other`.
     */
    [[nodiscard]] bool operator<(const TextPoint& other) const noexcept {
        return row != other.row ? row < other.row : column < other.column;
    }
};

/** A mouse-driven selection over the console text, from an anchor to a head
 * that may precede it. */
struct TextSelection {
    TextPoint anchor{};
    TextPoint head{};
    bool dragging{false};
    bool active{false};
};

/**
 * @brief Picks the text colour of a log level.
 * @param level Level of the line.
 * @return The theme colour; game output uses the secondary text colour.
 */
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

/**
 * @brief Measures the rendered width of the first `column` bytes of `text`.
 * @param text Line measured.
 * @param column Number of bytes included.
 * @return Width in pixels, 0 for a non-positive column.
 */
[[nodiscard]] float prefix_width(const std::string& text, int column) {
    if (column <= 0) {
        return 0.0F;
    }
    const char* begin = text.c_str();
    return ImGui::CalcTextSize(begin, begin + column).x;
}

/**
 * @brief Finds the column nearest to a horizontal offset within a line.
 * @param text Line measured.
 * @param offset Distance in pixels from the line start.
 * @return The column whose boundary is closest to `offset`, clamped to the
 * line.
 */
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

/**
 * @brief Orders the ends of a selection.
 * @param selection Selection whose anchor and head are sorted.
 * @return The earlier and the later point.
 */
[[nodiscard]] std::pair<TextPoint, TextPoint>
ordered(const TextSelection& selection) {
    if (selection.head < selection.anchor) {
        return {selection.head, selection.anchor};
    }
    return {selection.anchor, selection.head};
}

/**
 * @brief Extracts the text covered by a selection, one line per row.
 * @param log Console log read.
 * @param selection Selection to extract.
 * @return The selected text, or empty when the selection is inactive.
 */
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

/**
 * @brief Joins every log line, each terminated by a newline.
 * @param log Console log read.
 * @return The whole log text.
 */
[[nodiscard]] std::string all_text(const ConsoleLog& log) {
    std::string text;
    for (const LogLine& line : log.lines()) {
        text += line.text;
        text.push_back('\n');
    }
    return text;
}

/**
 * @brief Copies the selection to the clipboard, or the whole log when nothing
 * is selected.
 * @param log Console log read.
 * @param selection Current selection.
 */
void copy_selection(const ConsoleLog& log, const TextSelection& selection) {
    const std::string picked = selected_text(log, selection);
    static_cast<void>(
        set_clipboard_text(picked.empty() ? all_text(log) : picked));
}

/** Size and colour of the busy indicator. */
struct Spinner {
    float radius{};
    ImU32 color{};
};

/**
 * @brief Draws a rotating arc as a busy indicator at the cursor.
 * @param spinner Radius and colour.
 */
void draw_build_spinner(const Spinner& spinner) {
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    const float size = spinner.radius * 2.0F;
    ImGui::Dummy(ImVec2{size, size});
    const ImVec2 centre{origin.x + spinner.radius, origin.y + spinner.radius};
    const auto turn = static_cast<float>(ImGui::GetTime()) * 3.0F;
    ImDrawList* draw = ImGui::GetWindowDrawList();
    draw->PathClear();
    draw->PathArcTo(centre, spinner.radius - 1.0F, turn, turn + 4.2F, 24);
    draw->PathStroke(spinner.color, ImDrawFlags_None, 2.0F);
}

/**
 * @brief Draws the build spinner, status text and, when the total is known, a
 * progress bar.
 * @param builder Running project build.
 */
void draw_build_row(const ProjectBuilder& builder) {
    ImGui::SameLine();
    draw_build_spinner(
        Spinner{ImGui::GetTextLineHeight() * 0.5F, palette().accent});
    ImGui::SameLine();
    if (builder.total() > 0) {
        ImGui::Text("%s %d/%d", builder.status().c_str(), builder.done(),
                    builder.total());
        ImGui::SameLine();
        ImGui::SetNextItemWidth(ImGui::GetTextLineHeight() * 10.0F);
        ImGui::ProgressBar(builder.fraction(),
                           ImVec2{ImGui::GetTextLineHeight() * 10.0F,
                                  ImGui::GetTextLineHeight()},
                           "");
    } else {
        ImGui::Text("%s...", builder.status().c_str());
    }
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
    if (context.builder.running()) {
        if (ImGui::Button("Cancel Build")) {
            context.builder.cancel(context.console);
        }
    } else if (context.launcher.running()) {
        if (ImGui::Button(action_label(EditorAction::StopGame))) {
            context.actions.request(EditorAction::StopGame);
        }
    } else if (ImGui::Button(action_label(EditorAction::PlayGame))) {
        context.actions.request(EditorAction::PlayGame);
    }
    if (context.builder.running()) {
        draw_build_row(context.builder);
    } else {
        ImGui::SameLine();
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
        ImGui::Text("%zu lines, %zu errors", log.lines().size(),
                    log.error_count());
        ImGui::PopStyleColor();
    }

    if (!ImGui::BeginChild("output", ImVec2{0.0F, 0.0F},
                           ImGuiChildFlags_Borders,
                           ImGuiWindowFlags_HorizontalScrollbar)) {
        ImGui::EndChild();
        return;
    }

    static bool follow = true;
    const float line_height = ImGui::GetTextLineHeightWithSpacing();
    if (ImGui::IsWindowHovered() && ImGui::GetIO().MouseWheel != 0.0F) {
        follow = ImGui::GetIO().MouseWheel < 0.0F &&
                 ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - line_height;
    } else if (ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - line_height) {
        follow = true;
    }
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

    if (seen != log.revision()) {
        seen = log.revision();
    }
    if (follow) {
        ImGui::SetScrollY(static_cast<float>(line_count) * line_height);
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
