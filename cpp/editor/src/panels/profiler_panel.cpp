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
#include <utility>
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
constexpr double live_frame_interval_seconds = 0.5;

/** A zone name in the merged zone tree, with the indices of its child nodes. */
struct LayoutNode {
    std::uint32_t name{};
    std::vector<std::size_t> children;
};

/** A tree of zone names merged across calls, so repeated zones of a frame share
 * one row. */
class ZoneLayout final {
  public:
    /** @brief Creates a layout holding only the root node. */
    ZoneLayout() : nodes_(1) {}

    /**
     * @brief Finds or adds the child of a node named like a zone.
     * @param parent Parent node index.
     * @param zone Zone supplying the name.
     * @return The child node index.
     */
    [[nodiscard]] std::size_t child(std::size_t parent,
                                    const ProfileZone& zone) {
        for (const std::size_t existing : nodes_[parent].children) {
            if (nodes_[existing].name == zone.name) {
                return existing;
            }
        }
        const std::size_t created = nodes_.size();
        nodes_.push_back(LayoutNode{zone.name, {}});
        nodes_[parent].children.push_back(created);
        return created;
    }

    [[nodiscard]] std::vector<std::size_t>
    /**
     * @brief Assigns each zone of a frame to a layout node, adding nodes as
     * needed.
     * @param zones Zones in recording order; a parent precedes its children.
     * @return The node index of each zone; zones without a valid parent sit
     * under the root.
     */
    place(std::span<const ProfileZone> zones) {
        std::vector<std::size_t> placed(zones.size(), 0);
        for (std::size_t index = 0; index < zones.size(); ++index) {
            const std::int32_t parent = zones[index].parent;
            const std::size_t parent_node =
                parent >= 0 && static_cast<std::size_t>(parent) < index
                    ? placed[static_cast<std::size_t>(parent)]
                    : 0;
            placed[index] = child(parent_node, zones[index]);
        }
        return placed;
    }

    /** @brief Returns a node by index. */
    [[nodiscard]] const LayoutNode& node(std::size_t index) const {
        return nodes_[index];
    }
    /** @brief Returns the node count, including the root. */
    [[nodiscard]] std::size_t size() const noexcept {
        return nodes_.size();
    }
    /** @brief Resets the layout to only the root node. */
    void clear() {
        nodes_.assign(1, LayoutNode{});
    }

  private:
    std::vector<LayoutNode> nodes_;
};

/** The panel's persistent state: selected and live frames, zone layouts, pause
 * flag, cached summary and filter. */
struct ProfilerView {
    std::optional<std::uint64_t> selected;
    std::optional<std::uint64_t> live;
    double live_time{};
    ZoneLayout cpu_layout;
    ZoneLayout gpu_layout;
    ZoneLayout worker_layout;
    ZoneLayout startup_layout;
    bool paused{false};
    std::uint64_t summary_revision{~std::uint64_t{0}};
    double summary_time{};
    ProfileSummary summary;
    ImGuiTextFilter filter;
};

/** @brief Returns the panel's persistent state. */
[[nodiscard]] ProfilerView& view() {
    static ProfilerView state;
    return state;
}

/**
 * @brief Colours a frame by budget: error beyond 30 fps, warning beyond 60 fps,
 * otherwise accent.
 * @param milliseconds Frame duration.
 */
[[nodiscard]] ImU32 frame_color(double milliseconds) {
    if (milliseconds > slow_frame_ms) {
        return palette().error;
    }
    if (milliseconds > frame_budget_ms) {
        return palette().warning;
    }
    return palette().accent;
}

/**
 * @brief Derives a stable colour from a zone name.
 * @param name Zone name hashed to a hue.
 */
[[nodiscard]] ImU32 zone_color(std::string_view name) {
    const std::size_t hash = std::hash<std::string_view>{}(name);
    constexpr std::size_t hue_steps = 360;
    const float hue =
        static_cast<float>(hash % hue_steps) / static_cast<float>(hue_steps);
    return ImColor::HSV(hue, 0.45F, 0.70F);
}

/**
 * @brief Draws text in the secondary text colour.
 * @param text Text drawn.
 */
void secondary_text(const char* text) {
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
    ImGui::TextUnformatted(text);
    ImGui::PopStyleColor();
}

/**
 * @brief Looks up a frame by its index.
 * @param capture Capture searched.
 * @param index Frame index.
 * @return The frame, or null when it is not in the capture.
 */
[[nodiscard]] const ProfileFrame* find_frame(const ProfileCapture& capture,
                                             std::uint64_t index) {
    const auto found =
        std::ranges::find(capture.frames, index, &ProfileFrame::index);
    return found == capture.frames.end() ? nullptr : &*found;
}

/**
 * @brief Chooses the frame the detail tabs show: the selected one, else a live
 * frame refreshed twice a second.
 * @param capture Capture read.
 * @param state Panel state; a selection that no longer exists is cleared.
 * @return The frame, or null when the capture has none.
 */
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
    const double now = ImGui::GetTime();
    const ProfileFrame* live =
        state.live.has_value() ? find_frame(capture, *state.live) : nullptr;
    if (live == nullptr ||
        now - state.live_time >= live_frame_interval_seconds) {
        live = &capture.frames.back();
        state.live = live->index;
        state.live_time = now;
    }
    return live;
}

/**
 * @brief Recomputes the statistics summary when the capture changed, at most
 * twice a second while following and not while paused.
 * @param feed Profile source.
 * @param state Panel state receiving the summary.
 */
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

/**
 * @brief Shows a file dialog and loads the chosen `.vprof` capture into the
 * feed.
 * @param feed Feed that loads the file; it must outlive the dialog.
 * @param directory Directory the dialog starts in.
 */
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
                view().cpu_layout.clear();
                view().gpu_layout.clear();
                view().worker_layout.clear();
                view().startup_layout.clear();
            }
        });
}

/**
 * @brief Shows a save dialog and copies the feed's capture file to the chosen
 * path, logging the outcome.
 * @param feed Feed whose file is copied.
 * @param console Console receiving the result; it must outlive the dialog.
 */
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

/**
 * @brief Draws the pause, open, save, clear, profile-on-play and latest
 * controls, the capture description and any feed error.
 * @param context Editor state.
 * @param feed Profile source.
 * @param state Panel state.
 */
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
        state.cpu_layout.clear();
        state.gpu_layout.clear();
        state.worker_layout.clear();
        state.startup_layout.clear();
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

/**
 * @brief Converts a frame duration to a rate.
 * @param milliseconds Frame duration.
 * @return Frames per second, 0 for a non-positive duration.
 */
[[nodiscard]] double frames_per_second(double milliseconds) {
    constexpr double milliseconds_per_second = 1000.0;
    return milliseconds > 0.0 ? milliseconds_per_second / milliseconds : 0.0;
}

/**
 * @brief Draws the frame rate, 1% low and the CPU and GPU time percentiles on
 * one line.
 * @param summary Statistics of the capture.
 */
void draw_distribution_line(const ProfileSummary& summary) {
    const ProfileDistribution& cpu = summary.frame;
    const ProfileDistribution& gpu = summary.gpu;
    ImGui::Text("FPS %.0f  1%% low %.0f", frames_per_second(cpu.mean_ms),
                frames_per_second(cpu.p99_ms));
    ImGui::SameLine(0.0F, ImGui::GetFontSize() * 2.0F);
    ImGui::Text("Frame  mean %.2f  p50 %.2f  p95 %.2f  p99 %.2f  max %.2f ms",
                cpu.mean_ms, cpu.p50_ms, cpu.p95_ms, cpu.p99_ms, cpu.max_ms);
    ImGui::SameLine(0.0F, ImGui::GetFontSize() * 2.0F);
    ImGui::Text("GPU  mean %.2f  p95 %.2f  p99 %.2f  max %.2f ms", gpu.mean_ms,
                gpu.p95_ms, gpu.p99_ms, gpu.max_ms);
}

/**
 * @brief Draws a bar graph of recent frame times with a GPU line and the 60 and
 * 30 fps budgets, selecting a frame on click.
 * @param capture Capture read.
 * @param state Panel state receiving the selection.
 * @param summary Statistics used to scale the graph.
 */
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

/**
 * @brief Computes the nesting depth of each zone.
 * @param zones Zones in recording order.
 * @return The depth of each zone, 0 for those without a valid parent.
 */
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

/** Accumulated time and call count of a layout node within one frame. */
struct NodeTiming {
    double total_ms{};
    double child_ms{};
    int calls{};
};

/** Everything needed to draw a zone table: the capture, the layout, per-node
 * timings and the frame time. */
struct ZoneTree {
    const ProfileCapture& capture;
    const ZoneLayout& layout;
    std::vector<NodeTiming> timings;
    double frame_ms{};
};

/**
 * @brief Draws the table rows of a node's children recursively, with total,
 * self, share and call columns.
 * @param tree Capture, layout and timings.
 * @param node Node whose children are drawn.
 */
void draw_zone_rows(const ZoneTree& tree, std::size_t node) {
    for (const std::size_t index : tree.layout.node(node).children) {
        const LayoutNode& entry = tree.layout.node(index);
        const NodeTiming& timing = tree.timings[index];
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::PushID(static_cast<int>(index));
        ImGuiTreeNodeFlags flags = ImGuiTreeNodeFlags_SpanAllColumns;
        if (entry.children.empty()) {
            flags |=
                ImGuiTreeNodeFlags_Leaf | ImGuiTreeNodeFlags_NoTreePushOnOpen;
        } else if (node == 0) {
            flags |= ImGuiTreeNodeFlags_DefaultOpen;
        }
        const std::string label{tree.capture.name(entry.name)};
        const bool open = ImGui::TreeNodeEx(label.c_str(), flags);
        ImGui::TableNextColumn();
        ImGui::Text("%.3f", timing.total_ms);
        ImGui::TableNextColumn();
        ImGui::Text("%.3f", std::max(0.0, timing.total_ms - timing.child_ms));
        ImGui::TableNextColumn();
        ImGui::Text("%.1f%%", tree.frame_ms > 0.0
                                  ? timing.total_ms / tree.frame_ms * 100.0
                                  : 0.0);
        ImGui::TableNextColumn();
        ImGui::Text("%d", timing.calls);
        if (open && !entry.children.empty()) {
            draw_zone_rows(tree, index);
            ImGui::TreePop();
        }
        ImGui::PopID();
    }
}

/**
 * @brief Draws a table of the zones of one frame, merged by name and nested by
 * parent.
 * @param id ImGui table identifier.
 * @param capture Capture providing names.
 * @param layout Layout updated with the frame's zones.
 * @param zones Zones of the frame.
 * @param frame_ms Duration the share column is relative to.
 */
void draw_zone_table(const char* id, const ProfileCapture& capture,
                     ZoneLayout& layout, std::span<const ProfileZone> zones,
                     double frame_ms) {
    const std::vector<std::size_t> placed = layout.place(zones);
    if (layout.size() <= 1) {
        secondary_text("No zones recorded.");
        return;
    }
    ZoneTree tree{capture, layout, std::vector<NodeTiming>(layout.size()),
                  frame_ms};
    for (std::size_t index = 0; index < zones.size(); ++index) {
        NodeTiming& timing = tree.timings[placed[index]];
        timing.total_ms += zones[index].duration_ms;
        ++timing.calls;
        const std::int32_t parent = zones[index].parent;
        if (parent >= 0 && static_cast<std::size_t>(parent) < index) {
            tree.timings[placed[static_cast<std::size_t>(parent)]].child_ms +=
                zones[index].duration_ms;
        }
    }
    constexpr ImGuiTableFlags flags =
        ImGuiTableFlags_RowBg | ImGuiTableFlags_BordersInnerV |
        ImGuiTableFlags_Resizable | ImGuiTableFlags_SizingStretchProp;
    if (!ImGui::BeginTable(id, 5, flags)) {
        return;
    }
    ImGui::TableSetupColumn("Zone", ImGuiTableColumnFlags_WidthStretch, 4.0F);
    for (const char* column : {"ms", "Self ms", "Share", "Calls"}) {
        ImGui::TableSetupColumn(column, ImGuiTableColumnFlags_WidthStretch,
                                1.0F);
    }
    ImGui::TableHeadersRow();
    draw_zone_rows(tree, 0);
    ImGui::EndTable();
}

/**
 * @brief Draws the CPU, GPU and other-thread zone tables of a frame.
 * @param capture Capture providing names.
 * @param frame Frame shown.
 * @param state Panel state holding the layouts.
 */
void draw_frame_tab(const ProfileCapture& capture, const ProfileFrame& frame,
                    ProfilerView& state) {
    ImGui::Text("Frame %llu: CPU %.3f ms, GPU %.3f ms",
                static_cast<unsigned long long>(frame.index), frame.duration_ms,
                frame.gpu_ms());
    if (!ImGui::BeginChild("frame zones")) {
        ImGui::EndChild();
        return;
    }
    ImGui::SeparatorText("CPU");
    draw_zone_table("cpu zones", capture, state.cpu_layout, frame.cpu,
                    frame.duration_ms);
    ImGui::SeparatorText("GPU");
    draw_zone_table("gpu zones", capture, state.gpu_layout, frame.gpu,
                    frame.gpu_ms());
    ImGui::SeparatorText("Other threads");
    draw_zone_table("worker zones", capture, state.worker_layout, frame.workers,
                    frame.duration_ms);
    ImGui::EndChild();
}

/**
 * @brief Draws the startup duration, the first frame time and the startup zone
 * table.
 * @param capture Capture read.
 * @param state Panel state holding the layout.
 */
void draw_startup_tab(const ProfileCapture& capture, ProfilerView& state) {
    if (!capture.startup.has_value()) {
        secondary_text("This capture has no startup record.");
        return;
    }
    const ProfileFrame& startup = *capture.startup;
    ImGui::Text("Startup %.1f ms", startup.duration_ms);
    if (!capture.frames.empty()) {
        const ProfileFrame& first = capture.frames.front();
        ImGui::SameLine(0.0F, ImGui::GetFontSize() * 2.0F);
        ImGui::Text("First frame %.1f ms, GPU %.1f ms", first.duration_ms,
                    first.gpu_ms());
    }
    if (!ImGui::BeginChild("startup zones")) {
        ImGui::EndChild();
        return;
    }
    draw_zone_table("startup table", capture, state.startup_layout, startup.cpu,
                    startup.duration_ms);
    ImGui::EndChild();
}

/**
 * @brief Draws zones as nested bars scaled to a time span, labelled when wide
 * enough, with a tooltip on hover.
 * @param capture Capture providing names.
 * @param zones Zones drawn.
 * @param span_ms Duration mapped to the full width.
 * @param origin Top-left corner in pixels.
 * @param width Width in pixels.
 * @return The height used, 0 when nothing is drawn.
 */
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

/**
 * @brief Draws the CPU and GPU flame graphs of a frame.
 * @param capture Capture providing names.
 * @param frame Frame shown.
 */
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

/**
 * @brief Returns the heading of a profile track.
 * @param track Track named.
 */
[[nodiscard]] const char* track_label(ProfileTrack track) {
    switch (track) {
    case ProfileTrack::Cpu:
        return "CPU";
    case ProfileTrack::Gpu:
        return "GPU";
    case ProfileTrack::Worker:
        break;
    }
    return "Other threads";
}

/**
 * @brief Draws the filterable statistics table of every zone, grouped by track.
 * @param state Panel state holding the summary and filter.
 */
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
            ImGui::SeparatorText(track_label(statistic.track));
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

/**
 * @brief Returns the part of a counter name before the first slash.
 * @param name Counter name.
 * @return The group, or "other" when the name has no slash.
 */
[[nodiscard]] std::string_view counter_group(std::string_view name) {
    const std::size_t slash = name.find('/');
    return slash == std::string_view::npos ? std::string_view{"other"}
                                           : name.substr(0, slash);
}

/**
 * @brief Returns the part of a counter name after the first slash.
 * @param name Counter name.
 * @return The label, or the whole name when it has no slash.
 */
[[nodiscard]] std::string_view counter_label(std::string_view name) {
    const std::size_t slash = name.find('/');
    return slash == std::string_view::npos ? name : name.substr(slash + 1);
}

/**
 * @brief Draws one counter row with its value in the shown frame and its mean,
 * minimum and maximum.
 * @param capture Capture providing names.
 * @param frame Frame whose value is shown.
 * @param counter Statistics of the counter.
 */
void draw_counter_row(const ProfileCapture& capture, const ProfileFrame& frame,
                      const ProfileCounterStatistic& counter) {
    ImGui::TableNextRow();
    ImGui::TableNextColumn();
    const std::string label{counter_label(counter.name)};
    ImGui::Indent();
    ImGui::TextUnformatted(label.c_str());
    ImGui::Unindent();
    ImGui::TableNextColumn();
    const auto found =
        std::ranges::find_if(frame.counters, [&](const ProfileCounter& entry) {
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

/**
 * @brief Draws the counters table, grouped by name prefix.
 * @param capture Capture providing names.
 * @param frame Frame whose values are shown.
 * @param state Panel state holding the summary.
 */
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
    const std::vector<ProfileCounterStatistic>& counters =
        state.summary.counters;
    std::size_t index = 0;
    while (index < counters.size()) {
        const std::string group{counter_group(counters[index].name)};
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        const bool open = ImGui::TreeNodeEx(
            group.c_str(), ImGuiTreeNodeFlags_SpanAllColumns |
                               ImGuiTreeNodeFlags_DefaultOpen |
                               ImGuiTreeNodeFlags_NoTreePushOnOpen);
        for (; index < counters.size() &&
               counter_group(counters[index].name) == group;
             ++index) {
            if (open) {
                draw_counter_row(capture, frame, counters[index]);
            }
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
        draw_frame_tab(capture, *frame, state);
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
    if (ImGui::BeginTabItem("Startup")) {
        draw_startup_tab(capture, state);
        ImGui::EndTabItem();
    }
    if (ImGui::BeginTabItem("Counters")) {
        draw_counters_tab(capture, *frame, state);
        ImGui::EndTabItem();
    }
    ImGui::EndTabBar();
}

} // namespace voxel::editor
