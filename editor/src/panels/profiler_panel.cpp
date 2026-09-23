#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/settings.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "run/game_launcher.hpp"
#include "run/profile_feed.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <imgui.h>
#include <optional>
#include <span>
#include <string>
#include <system_error>
#include <vector>
#include <voxel/desktop.hpp>
#include <voxel/profile_capture.hpp>

namespace voxel::editor {
namespace {

constexpr float graph_height = 96.0F;
constexpr float bar_width = 3.0F;
constexpr float timeline_row_height = 18.0F;
constexpr double frame_budget_ms = 1000.0 / 60.0;
constexpr double slow_frame_ms = 1000.0 / 30.0;
constexpr double summary_interval_seconds = 0.5;
constexpr int default_open_depth = 2;

struct ProfilerView {
    std::optional<std::uint64_t> selected;
    bool paused{false};
    std::uint64_t summary_revision{~std::uint64_t{0}};
    double summary_time{};
    ProfileSummary summary;
    ImGuiTextFilter filter;
};

[[nodiscard]] ProfilerView& view() {
    static ProfilerView state;
    return state;
}

[[nodiscard]] ImU32 frame_color(double milliseconds) {
    if (milliseconds > slow_frame_ms) {
        return palette().error;
    }
    if (milliseconds > frame_budget_ms) {
        return palette().warning;
    }
    return palette().accent;
}

[[nodiscard]] ImU32 zone_color(std::string_view name) {
    const std::size_t hash = std::hash<std::string_view>{}(name);
    constexpr std::size_t hue_steps = 360;
    const float hue =
        static_cast<float>(hash % hue_steps) / static_cast<float>(hue_steps);
    return ImColor::HSV(hue, 0.45F, 0.70F);
}

void secondary_text(const char* text) {
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
    ImGui::TextUnformatted(text);
    ImGui::PopStyleColor();
}

[[nodiscard]] const ProfileFrame* find_frame(const ProfileCapture& capture,
                                             std::uint64_t index) {
    const auto found =
        std::ranges::find(capture.frames, index, &ProfileFrame::index);
    return found == capture.frames.end() ? nullptr : &*found;
}

[[nodiscard]] const ProfileFrame* shown_frame(const ProfileCapture& capture,
                                              ProfilerView& state) {
    if (capture.frames.empty()) {
        return nullptr;
    }
    if (state.selected.has_value()) {
        if (const ProfileFrame* frame = find_frame(capture, *state.selected);
            frame != nullptr) {
            return frame;
        }
        state.selected.reset();
    }
    return &capture.frames.back();
}

void refresh_summary(const ProfileFeed& feed, ProfilerView& state) {
    const double now = ImGui::GetTime();
    const bool stale = state.summary_revision != feed.revision();
    const bool due = !feed.following() ||
                     now - state.summary_time >= summary_interval_seconds;
    if (!stale || !due || (state.paused && state.summary_time != 0.0)) {
        return;
    }
    state.summary = summarize_profile(feed.capture());
    state.summary_revision = feed.revision();
    state.summary_time = now;
}

void open_capture(ProfileFeed& feed, const std::filesystem::path& directory) {
    FileDialog dialog;
    dialog.title = "Open Profile Capture";
    dialog.directory = directory;
    dialog.filters.push_back(FileFilter{"Profile capture", "vprof"});
    show_open_file_dialog(
        dialog, [&feed](std::span<const std::filesystem::path> paths) {
            if (!paths.empty()) {
                feed.load(paths.front());
                view().selected.reset();
            }
        });
}

void save_capture(const ProfileFeed& feed, ConsoleLog& console) {
    const std::filesystem::path& source = feed.path();
    FileDialog dialog;
    dialog.title = "Save Profile Capture";
    dialog.directory = source.parent_path();
    dialog.filters.push_back(FileFilter{"Profile capture", "vprof"});
    show_save_file_dialog(
        dialog,
        [source, &console](std::span<const std::filesystem::path> paths) {
            if (paths.empty()) {
                return;
            }
            std::filesystem::path target = paths.front();
            if (target.extension().empty()) {
                target.replace_extension(".vprof");
            }
            std::error_code failure;
            std::filesystem::copy_file(
                source, target,
                std::filesystem::copy_options::overwrite_existing, failure);
            if (failure) {
                console.error("Could not save the profile capture: " +
                              failure.message());
            } else {
                console.success("Saved profile capture " + target.string());
            }
        });
}

void draw_toolbar(EditorContext& context, ProfileFeed& feed,
                  ProfilerView& state) {
    if (feed.following()) {
        if (ImGui::Button(state.paused ? "Resume" : "Pause")) {
            state.paused = !state.paused;
        }
        ImGui::SameLine();
    }
    if (ImGui::Button("Open...")) {
        open_capture(feed, context.project_root.empty()
                               ? std::filesystem::path{}
                               : context.project_root);
    }
    ImGui::SameLine();
    ImGui::BeginDisabled(feed.path().empty() || feed.capture().frames.empty());
    if (ImGui::Button("Save As...")) {
        save_capture(feed, context.console);
    }
    ImGui::EndDisabled();
    ImGui::SameLine();
    if (ImGui::Button("Clear")) {
        feed.clear();
        state.selected.reset();
    }
    ImGui::SameLine();
    ImGui::Checkbox("Profile on Play", &context.settings.profile_game);
    ImGui::SameLine();
    if (state.selected.has_value() && ImGui::Button("Latest")) {
        state.selected.reset();
    }
    ImGui::SameLine();
    const std::string source =
        feed.path().empty()
            ? std::string{"No capture. Press Play, or open a .vprof file."}
            : (feed.following() ? "Live " : "File ") +
                  feed.path().filename().string() + ", " +
                  std::to_string(feed.capture().frames.size()) + " frames";
    secondary_text(source.c_str());
    if (!feed.error().empty()) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().error));
        ImGui::TextWrapped("%s", feed.error().c_str());
        ImGui::PopStyleColor();
    }
}

void draw_distribution_line(const ProfileSummary& summary) {
    const ProfileDistribution& cpu = summary.frame;
    const ProfileDistribution& gpu = summary.gpu;
    ImGui::Text("Frame  mean %.2f  p50 %.2f  p95 %.2f  p99 %.2f  max %.2f ms",
                cpu.mean_ms, cpu.p50_ms, cpu.p95_ms, cpu.p99_ms, cpu.max_ms);
    ImGui::SameLine(0.0F, ImGui::GetFontSize() * 2.0F);
    ImGui::Text("GPU  mean %.2f  p95 %.2f  p99 %.2f  max %.2f ms", gpu.mean_ms,
                gpu.p95_ms, gpu.p99_ms, gpu.max_ms);
}

void draw_frame_graph(const ProfileCapture& capture, ProfilerView& state,
                      const ProfileSummary& summary) {
    const float width = ImGui::GetContentRegionAvail().x;
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    const ImVec2 size{width, graph_height};
    ImGui::InvisibleButton("frame graph", size);
    const bool hovered = ImGui::IsItemHovered();
    ImDrawList* draw = ImGui::GetWindowDrawList();
    draw->AddRectFilled(origin, ImVec2{origin.x + size.x, origin.y + size.y},
                        palette().input_field);

    const auto visible =
        std::min(capture.frames.size(),
                 static_cast<std::size_t>(std::max(1.0F, width / bar_width)));
    const std::size_t first = capture.frames.size() - visible;
    const double scale_ms =
        std::max({slow_frame_ms * 1.1, summary.frame.p99_ms * 1.25});
    const auto y_for = [&](double milliseconds) {
        const double clamped = std::min(milliseconds, scale_ms);
        return origin.y + size.y -
               static_cast<float>(clamped / scale_ms) * size.y;
    };
    for (const double budget : {frame_budget_ms, slow_frame_ms}) {
        const float y = y_for(budget);
        draw->AddLine(ImVec2{origin.x, y}, ImVec2{origin.x + size.x, y},
                      palette().border);
    }

    std::optional<std::size_t> hovered_frame;
    const float mouse_x = ImGui::GetIO().MousePos.x;
    for (std::size_t offset = 0; offset < visible; ++offset) {
        const ProfileFrame& frame = capture.frames[first + offset];
        const float x0 = origin.x + static_cast<float>(offset) * bar_width;
        const float x1 = x0 + bar_width - 1.0F;
        const bool is_selected =
            state.selected.has_value() && *state.selected == frame.index;
        draw->AddRectFilled(
            ImVec2{x0, y_for(frame.duration_ms)}, ImVec2{x1, origin.y + size.y},
            is_selected ? palette().text : frame_color(frame.duration_ms));
        const double gpu = frame.gpu_ms();
        if (gpu > 0.0) {
            const float y = y_for(gpu);
            draw->AddLine(ImVec2{x0, y}, ImVec2{x1 + 1.0F, y}, palette().axis_z,
                          2.0F);
        }
        if (hovered && mouse_x >= x0 && mouse_x < x0 + bar_width) {
            hovered_frame = first + offset;
        }
    }
    if (hovered_frame.has_value()) {
        const ProfileFrame& frame = capture.frames[*hovered_frame];
        ImGui::SetTooltip("Frame %llu\nCPU %.2f ms\nGPU %.2f ms",
                          static_cast<unsigned long long>(frame.index),
                          frame.duration_ms, frame.gpu_ms());
        if (ImGui::IsMouseClicked(ImGuiMouseButton_Left)) {
            state.selected = frame.index;
        }
    }
}

[[nodiscard]] std::vector<int> zone_depths(std::span<const ProfileZone> zones) {
    std::vector<int> depths(zones.size(), 0);
    for (std::size_t index = 0; index < zones.size(); ++index) {
        const std::int32_t parent = zones[index].parent;
        if (parent >= 0 && static_cast<std::size_t>(parent) < index) {
            depths[index] = depths[static_cast<std::size_t>(parent)] + 1;
        }
    }
    return depths;
}

struct ZoneTree {
    const ProfileCapture& capture;
    std::span<const ProfileZone> zones;
    std::vector<std::vector<std::size_t>> children;
    std::vector<int> depths;
    double total_ms{};
};

[[nodiscard]] std::vector<std::vector<std::size_t>>
child_lists(std::span<const ProfileZone> zones) {
    std::vector<std::vector<std::size_t>> children(zones.size() + 1);
    for (std::size_t index = 0; index < zones.size(); ++index) {
        const std::int32_t parent = zones[index].parent;
        const std::size_t slot =
            parent >= 0 && static_cast<std::size_t>(parent) < index
                ? static_cast<std::size_t>(parent)
                : zones.size();
        children[slot].push_back(index);
    }
    return children;
}

void draw_zone_rows(const ZoneTree& tree, std::size_t slot) {
    for (const std::size_t index : tree.children[slot]) {
        const ProfileZone& zone = tree.zones[index];
        double child_ms = 0.0;
        for (const std::size_t child : tree.children[index]) {
            child_ms += tree.zones[child].duration_ms;
        }
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::PushID(static_cast<int>(index));
        ImGuiTreeNodeFlags flags = ImGuiTreeNodeFlags_SpanAllColumns;
        if (tree.children[index].empty()) {
            flags |=
                ImGuiTreeNodeFlags_Leaf | ImGuiTreeNodeFlags_NoTreePushOnOpen;
        } else if (tree.depths[index] < default_open_depth) {
            flags |= ImGuiTreeNodeFlags_DefaultOpen;
        }
        const std::string label{tree.capture.name(zone.name)};
        const bool open = ImGui::TreeNodeEx(label.c_str(), flags);
        ImGui::TableNextColumn();
        ImGui::Text("%.3f", zone.duration_ms);
        ImGui::TableNextColumn();
        ImGui::Text("%.3f", std::max(0.0, zone.duration_ms - child_ms));
        ImGui::TableNextColumn();
        ImGui::Text("%.1f%%", tree.total_ms > 0.0
                                  ? zone.duration_ms / tree.total_ms * 100.0
                                  : 0.0);
        if (open && !tree.children[index].empty()) {
            draw_zone_rows(tree, index);
            ImGui::TreePop();
        }
        ImGui::PopID();
    }
}

void draw_zone_table(const char* id, const ProfileCapture& capture,
                     std::span<const ProfileZone> zones, double total_ms) {
    if (zones.empty()) {
        secondary_text("No zones recorded.");
        return;
    }
    constexpr ImGuiTableFlags flags =
        ImGuiTableFlags_RowBg | ImGuiTableFlags_BordersInnerV |
        ImGuiTableFlags_Resizable | ImGuiTableFlags_SizingStretchProp;
    if (!ImGui::BeginTable(id, 4, flags)) {
        return;
    }
    ImGui::TableSetupColumn("Zone", ImGuiTableColumnFlags_WidthStretch, 4.0F);
    ImGui::TableSetupColumn("ms", ImGuiTableColumnFlags_WidthStretch, 1.0F);
    ImGui::TableSetupColumn("Self ms", ImGuiTableColumnFlags_WidthStretch,
                            1.0F);
    ImGui::TableSetupColumn("Share", ImGuiTableColumnFlags_WidthStretch, 1.0F);
    ImGui::TableHeadersRow();
    const ZoneTree tree{capture, zones, child_lists(zones), zone_depths(zones),
                        total_ms};
    draw_zone_rows(tree, zones.size());
    ImGui::EndTable();
}

void draw_frame_tab(const ProfileCapture& capture, const ProfileFrame& frame) {
    ImGui::Text("Frame %llu: CPU %.3f ms, GPU %.3f ms",
                static_cast<unsigned long long>(frame.index), frame.duration_ms,
                frame.gpu_ms());
    if (!ImGui::BeginChild("frame zones")) {
        ImGui::EndChild();
        return;
    }
    ImGui::SeparatorText("CPU");
    draw_zone_table("cpu zones", capture, frame.cpu, frame.duration_ms);
    ImGui::SeparatorText("GPU");
    draw_zone_table("gpu zones", capture, frame.gpu, frame.gpu_ms());
    ImGui::EndChild();
}

float draw_flame(const ProfileCapture& capture,
                 std::span<const ProfileZone> zones, double span_ms,
                 ImVec2 origin, float width) {
    if (zones.empty() || span_ms <= 0.0) {
        return 0.0F;
    }
    const std::vector<int> depths = zone_depths(zones);
    const int rows = *std::ranges::max_element(depths) + 1;
    ImDrawList* draw = ImGui::GetWindowDrawList();
    const ImVec2 mouse = ImGui::GetIO().MousePos;
    const bool window_hovered = ImGui::IsWindowHovered();
    double origin_ms = zones.front().begin_ms;
    for (const ProfileZone& zone : zones) {
        origin_ms = std::min(origin_ms, zone.begin_ms);
    }
    const double pixels_per_ms = static_cast<double>(width) / span_ms;
    for (std::size_t index = 0; index < zones.size(); ++index) {
        const ProfileZone& zone = zones[index];
        const auto x0 =
            origin.x +
            static_cast<float>((zone.begin_ms - origin_ms) * pixels_per_ms);
        const float x1 =
            std::max(x0 + 1.0F,
                     x0 + static_cast<float>(zone.duration_ms * pixels_per_ms));
        const float y0 =
            origin.y + static_cast<float>(depths[index]) * timeline_row_height;
        const float y1 = y0 + timeline_row_height - 1.0F;
        const std::string_view name = capture.name(zone.name);
        draw->AddRectFilled(ImVec2{x0, y0}, ImVec2{x1, y1}, zone_color(name));
        const float text_width =
            ImGui::CalcTextSize(name.data(), name.data() + name.size()).x;
        if (x1 - x0 > text_width + 4.0F) {
            draw->AddText(ImVec2{x0 + 2.0F, y0 + 1.0F}, palette().text,
                          name.data(), name.data() + name.size());
        }
        if (window_hovered && mouse.x >= x0 && mouse.x < x1 && mouse.y >= y0 &&
            mouse.y < y1) {
            const std::string label{name};
            ImGui::SetTooltip("%s\n%.3f ms", label.c_str(), zone.duration_ms);
        }
    }
    return static_cast<float>(rows) * timeline_row_height;
}

void draw_timeline_tab(const ProfileCapture& capture,
                       const ProfileFrame& frame) {
    if (!ImGui::BeginChild("timeline", ImVec2{0.0F, 0.0F}, ImGuiChildFlags_None,
                           ImGuiWindowFlags_HorizontalScrollbar)) {
        ImGui::EndChild();
        return;
    }
    const float width = ImGui::GetContentRegionAvail().x;
    secondary_text("CPU, scaled to the frame");
    ImVec2 origin = ImGui::GetCursorScreenPos();
    float height =
        draw_flame(capture, frame.cpu, frame.duration_ms, origin, width);
    ImGui::Dummy(ImVec2{width, height});
    secondary_text("GPU, scaled to the GPU frame");
    origin = ImGui::GetCursorScreenPos();
    height = draw_flame(capture, frame.gpu, frame.gpu_ms(), origin, width);
    ImGui::Dummy(ImVec2{width, height});
    ImGui::EndChild();
}

void draw_summary_tab(ProfilerView& state) {
    state.filter.Draw("Filter", ImGui::GetFontSize() * 16.0F);
    constexpr ImGuiTableFlags flags =
        ImGuiTableFlags_RowBg | ImGuiTableFlags_BordersInnerV |
        ImGuiTableFlags_Resizable | ImGuiTableFlags_ScrollY |
        ImGuiTableFlags_SizingStretchProp;
    if (!ImGui::BeginTable("summary", 8, flags)) {
        return;
    }
    ImGui::TableSetupScrollFreeze(0, 1);
    ImGui::TableSetupColumn("Zone", ImGuiTableColumnFlags_WidthStretch, 4.0F);
    for (const char* column :
         {"Mean", "Self", "p50", "p95", "p99", "Max", "Calls"}) {
        ImGui::TableSetupColumn(column, ImGuiTableColumnFlags_WidthStretch,
                                1.0F);
    }
    ImGui::TableHeadersRow();
    const float indent = ImGui::GetStyle().IndentSpacing;
    std::optional<ProfileTrack> track;
    for (const ProfileStatistic& statistic : state.summary.zones) {
        if (!state.filter.PassFilter(statistic.path.c_str())) {
            continue;
        }
        if (track != statistic.track) {
            track = statistic.track;
            ImGui::TableNextRow();
            ImGui::TableNextColumn();
            ImGui::SeparatorText(statistic.track == ProfileTrack::Cpu ? "CPU"
                                                                      : "GPU");
        }
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::Indent(indent * static_cast<float>(statistic.depth));
        ImGui::TextUnformatted(statistic.name.c_str());
        if (ImGui::IsItemHovered()) {
            ImGui::SetTooltip("%s", statistic.path.c_str());
        }
        ImGui::Unindent(indent * static_cast<float>(statistic.depth));
        for (const double value :
             {statistic.mean_ms, statistic.self_ms, statistic.p50_ms,
              statistic.p95_ms, statistic.p99_ms, statistic.max_ms}) {
            ImGui::TableNextColumn();
            ImGui::Text("%.3f", value);
        }
        ImGui::TableNextColumn();
        ImGui::Text("%.2f", statistic.calls);
    }
    ImGui::EndTable();
}

void draw_counters_tab(const ProfileCapture& capture, const ProfileFrame& frame,
                       const ProfilerView& state) {
    constexpr ImGuiTableFlags flags =
        ImGuiTableFlags_RowBg | ImGuiTableFlags_BordersInnerV |
        ImGuiTableFlags_Resizable | ImGuiTableFlags_ScrollY |
        ImGuiTableFlags_SizingStretchProp;
    if (!ImGui::BeginTable("counters", 5, flags)) {
        return;
    }
    ImGui::TableSetupScrollFreeze(0, 1);
    ImGui::TableSetupColumn("Counter", ImGuiTableColumnFlags_WidthStretch,
                            3.0F);
    for (const char* column : {"Frame", "Mean", "Min", "Max"}) {
        ImGui::TableSetupColumn(column, ImGuiTableColumnFlags_WidthStretch,
                                1.0F);
    }
    ImGui::TableHeadersRow();
    for (const ProfileCounterStatistic& counter : state.summary.counters) {
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::TextUnformatted(counter.name.c_str());
        ImGui::TableNextColumn();
        const auto found = std::ranges::find_if(
            frame.counters, [&](const ProfileCounter& entry) {
                return capture.name(entry.name) == counter.name;
            });
        if (found != frame.counters.end()) {
            ImGui::Text("%.2f", found->value);
        }
        for (const double value : {counter.mean, counter.min, counter.max}) {
            ImGui::TableNextColumn();
            ImGui::Text("%.2f", value);
        }
    }
    ImGui::EndTable();
}

} // namespace

void draw_profiler_panel(EditorContext& context) {
    ProfileFeed& feed = context.launcher.profile();
    ProfilerView& state = view();
    draw_toolbar(context, feed, state);
    const ProfileCapture& capture = feed.capture();
    if (capture.frames.empty()) {
        secondary_text("Frames appear here while the game runs.");
        return;
    }
    refresh_summary(feed, state);
    if (state.paused && !state.selected.has_value()) {
        state.selected = capture.frames.back().index;
    }
    draw_distribution_line(state.summary);
    draw_frame_graph(capture, state, state.summary);
    const ProfileFrame* frame = shown_frame(capture, state);
    if (frame == nullptr || !ImGui::BeginTabBar("profiler tabs")) {
        return;
    }
    if (ImGui::BeginTabItem("Frame")) {
        draw_frame_tab(capture, *frame);
        ImGui::EndTabItem();
    }
    if (ImGui::BeginTabItem("Timeline")) {
        draw_timeline_tab(capture, *frame);
        ImGui::EndTabItem();
    }
    if (ImGui::BeginTabItem("Summary")) {
        draw_summary_tab(state);
        ImGui::EndTabItem();
    }
    if (ImGui::BeginTabItem("Counters")) {
        draw_counters_tab(capture, *frame, state);
        ImGui::EndTabItem();
    }
    ImGui::EndTabBar();
}

} // namespace voxel::editor
