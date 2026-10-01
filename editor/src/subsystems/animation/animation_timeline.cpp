#include "subsystems/animation/animation_timeline.hpp"

#include "app/actions.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <imgui.h>
#include <string>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

constexpr float header_width = 224.0F;
constexpr float row_height = 24.0F;
constexpr float ruler_height = 26.0F;
constexpr float key_radius = 5.5F;
constexpr float minimum_visible_seconds = 0.25F;

/** @brief Returns the storage for the pending clip request. */
std::string& requested() {
    static std::string wanted;
    return wanted;
}

/** @brief Returns the storage for the pointer to the panel's visibility flag.
 */
bool*& panel_visible() {
    static bool* flag = nullptr;
    return flag;
}

constexpr std::array<const char*, 3> loop_labels{"None", "Linear", "Ping-pong"};
constexpr std::array<const char*, 5> kind_labels{"Position", "Rotation",
                                                 "Scale", "Active", "Event"};
constexpr std::array<const char*, 3> interpolation_labels{"Nearest", "Linear",
                                                          "Cubic"};
constexpr std::array<const char*, 7> transition_labels{
    "Linear", "Sine", "Quad", "Cubic", "Expo", "Circ", "Back"};
constexpr std::array<const char*, 4> ease_labels{"In", "Out", "In-out",
                                                 "Out-in"};
constexpr std::array<float, 8> tick_choices{0.05F, 0.1F, 0.25F, 0.5F,
                                            1.0F,  2.0F, 5.0F,  10.0F};

/**
 * @brief Picks the smallest ruler tick interval that is at least 56 pixels
 * wide.
 * @param pixels_per_second Current timeline scale.
 * @return The interval in seconds.
 */
[[nodiscard]] float tick_spacing(float pixels_per_second) {
    for (const float choice : tick_choices) {
        if (choice * pixels_per_second >= 56.0F) {
            return choice;
        }
    }
    return tick_choices.back();
}

/** Fill and outline colours of a key marker. */
struct DiamondStyle {
    ImU32 fill{};
    ImU32 outline{};
};

/**
 * @brief Draws a filled, outlined diamond.
 * @param list Draw list receiving the shape.
 * @param centre Centre of the diamond.
 * @param radius Distance from the centre to each point.
 * @param style Fill and outline colours.
 */
void draw_diamond(ImDrawList* list, ImVec2 centre, float radius,
                  DiamondStyle style) {
    const std::array<ImVec2, 4> points{ImVec2{centre.x, centre.y - radius},
                                       ImVec2{centre.x + radius, centre.y},
                                       ImVec2{centre.x, centre.y + radius},
                                       ImVec2{centre.x - radius, centre.y}};
    list->AddConvexPolyFilled(points.data(), static_cast<int>(points.size()),
                              style.fill);
    list->AddPolyline(points.data(), static_cast<int>(points.size()),
                      style.outline, ImDrawFlags_Closed, 1.5F);
}

/**
 * @brief Picks the colour of a track kind.
 * @param kind Track kind.
 * @return The theme colour; events use the warning colour.
 */
[[nodiscard]] ImU32 track_color(AnimationTrackKind kind) {
    switch (kind) {
    case AnimationTrackKind::Position:
        return palette().axis_x;
    case AnimationTrackKind::Rotation:
        return palette().axis_y;
    case AnimationTrackKind::Scale:
        return palette().accent;
    case AnimationTrackKind::Active:
        return palette().axis_z;
    case AnimationTrackKind::Event:
        break;
    }
    return palette().warning;
}

/**
 * @brief Formats a time with two decimals.
 * @param seconds Time in seconds.
 * @return The formatted text.
 */
[[nodiscard]] std::string time_text(float seconds) {
    std::array<char, 32> text{};
    std::snprintf(text.data(), text.size(), "%.2f",
                  static_cast<double>(seconds));
    return std::string{text.data()};
}

/**
 * @brief Returns the primary selected node of the open document.
 * @param context Editor state.
 * @return The node, or an empty identifier without a document.
 */
[[nodiscard]] Guid selected_node(EditorContext& context) {
    const Document* document = context.document();
    return document == nullptr ? Guid{} : document->selection().primary();
}

} // namespace

float TimelineLane::x_of(float seconds) const noexcept {
    return left + ((seconds - seconds_at_left) * pixels_per_second);
}

float TimelineLane::seconds_at(float x) const noexcept {
    return pixels_per_second <= 0.0F
               ? seconds_at_left
               : seconds_at_left + ((x - left) / pixels_per_second);
}

void open_animation_clip(const std::string& relative) {
    requested() = relative;
    if (!relative.empty() && panel_visible() != nullptr) {
        *panel_visible() = true;
    }
}

const std::string& requested_animation_clip() noexcept {
    return requested();
}

std::string AnimationPanel::id() const {
    return "animation";
}

std::string AnimationPanel::title() const {
    return "Animation";
}

bool* AnimationPanel::visible() noexcept {
    panel_visible() = &visible_;
    return &visible_;
}

void AnimationPanel::load(EditorContext& context, const std::string& relative) {
    restore_preview(context);
    error_.clear();
    dirty_ = false;
    playback_.playing = false;
    playhead_ = 0.0F;
    playback_.direction = 1.0F;
    scroll_seconds_ = 0.0F;
    selected_ = KeyRef{};
    dragging_ = KeyRef{};
    relative_ = relative;
    clip_ = AnimationClipAsset{};
    try {
        clip_ = load_animation_clip(context.assets.root() / relative);
    } catch (const std::exception& problem) {
        error_ = problem.what();
        relative_.clear();
    }
}

void AnimationPanel::save(EditorContext& context) {
    if (relative_.empty()) {
        return;
    }
    try {
        static_cast<void>(
            save_animation_clip(clip_, context.assets.root() / relative_,
                                project_state_directory(context.project_root)));
        context.assets.forget(relative_);
        context.assets.rescan();
        context.project_tree.rescan();
        dirty_ = false;
        context.console.success("Saved " + relative_);
    } catch (const std::exception& problem) {
        error_ = problem.what();
        context.console.error(problem.what());
    }
}

void AnimationPanel::poll_save(EditorContext& context) {
    if (relative_.empty() ||
        !ImGui::IsWindowFocused(ImGuiFocusedFlags_RootAndChildWindows) ||
        !ImGui::IsKeyChordPressed(ImGuiMod_Ctrl | ImGuiKey_S)) {
        return;
    }
    context.actions.withdraw(EditorAction::SaveDocument);
    if (dirty_) {
        save(context);
    }
}

float snap_seconds(float seconds, SnapGrid grid) noexcept {
    const float clamped = std::clamp(seconds, 0.0F, grid.duration_seconds);
    if (!grid.snap) {
        return clamped;
    }
    const float step = std::max(grid.step_seconds, 0.001F);
    return std::clamp(std::round(clamped / step) * step, 0.0F,
                      grid.duration_seconds);
}

float advance_playhead(float position, float delta_seconds,
                       const AnimationClipAsset& clip,
                       PlaybackState& playback) noexcept {
    const float length = std::max(clip.duration_seconds, 0.0F);
    if (!playback.playing || length <= 0.0F) {
        return std::clamp(position, 0.0F, length);
    }
    if (clip.loop != AnimationLoopMode::PingPong) {
        playback.direction = 1.0F;
    }
    float moved = position + (delta_seconds * playback.direction);
    switch (clip.loop) {
    case AnimationLoopMode::None:
        if (moved >= length) {
            moved = length;
            playback.playing = false;
        }
        break;
    case AnimationLoopMode::Linear:
        moved = std::fmod(moved, length);
        if (moved < 0.0F) {
            moved += length;
        }
        break;
    case AnimationLoopMode::PingPong:
        if (moved > length) {
            moved = length;
            playback.direction = -playback.direction;
        } else if (moved < 0.0F) {
            moved = 0.0F;
            playback.direction = -playback.direction;
        }
        break;
    }
    return std::clamp(moved, 0.0F, length);
}

float AnimationPanel::snapped(float seconds) const noexcept {
    return snap_seconds(
        seconds, SnapGrid{clip_.step_seconds, clip_.duration_seconds, snap_});
}

void AnimationPanel::advance(float delta_seconds) {
    playhead_ = advance_playhead(playhead_, delta_seconds, clip_, playback_);
}

void AnimationPanel::insert_key(EditorContext& context, KeySlot slot) {
    if (slot.track >= clip_.tracks.size()) {
        return;
    }
    AnimationTrack& lane = clip_.tracks[slot.track];
    AnimationKey key;
    key.time = snapped(slot.time);
    const Document* document = context.document();
    const Guid node = selected_node(context);
    const EntityRecord* record = document != nullptr && node.valid()
                                     ? find_entity(document->content(), node)
                                     : nullptr;
    switch (lane.kind) {
    case AnimationTrackKind::Position:
        key.vector = record != nullptr
                         ? record->transform.origin
                         : sample_animation_vector(lane, key.time, Vec3{});
        break;
    case AnimationTrackKind::Rotation:
        key.rotation = record != nullptr
                           ? basis_rotation(record->transform.basis)
                           : sample_animation_rotation(lane, key.time, Quat{});
        break;
    case AnimationTrackKind::Scale:
        key.vector = record != nullptr
                         ? basis_scale(record->transform.basis)
                         : sample_animation_vector(lane, key.time,
                                                   animation_default_scale);
        break;
    case AnimationTrackKind::Active:
        key.flag = record != nullptr
                       ? record->active
                       : sample_animation_flag(lane, key.time, true);
        break;
    case AnimationTrackKind::Event:
        key.event = "event";
        break;
    }
    selected_ =
        KeyRef{slot.track, set_animation_key(lane, std::move(key)), true};
    dirty_ = true;
}

void AnimationPanel::erase_selected() {
    if (!selected_.valid || selected_.track >= clip_.tracks.size()) {
        return;
    }
    AnimationTrack& lane = clip_.tracks[selected_.track];
    if (selected_.key >= lane.keys.size()) {
        return;
    }
    lane.keys.erase(lane.keys.begin() +
                    static_cast<std::ptrdiff_t>(selected_.key));
    selected_ = KeyRef{};
    dirty_ = true;
}

Guid AnimationPanel::player_node(EditorContext& context) const {
    const Document* document = context.document();
    if (document == nullptr || !clip_.id.valid()) {
        return {};
    }
    const Guid selected = selected_node(context);
    Guid fallback{};
    for (const EntityRecord& entity : document->content().entities) {
        const ComponentRecord* player =
            entity.find_component(component_keys::animation_player);
        if (player == nullptr) {
            continue;
        }
        const PropertyValue* clips = player->find("clips");
        if (clips == nullptr) {
            continue;
        }
        for (const PropertyValue& item : clips->items) {
            if (item.asset.asset != clip_.id) {
                continue;
            }
            if (entity.id == selected) {
                return entity.id;
            }
            if (!fallback.valid()) {
                fallback = entity.id;
            }
        }
    }
    return fallback.valid() ? fallback : selected;
}

void AnimationPanel::apply_preview(EditorContext& context) {
    Scene* scene = context.scene;
    const Document* document = context.document();
    if (scene == nullptr || document == nullptr) {
        return;
    }
    const Guid node = player_node(context);
    const EntityHandle owner = context.preview.entity_for(node);
    if (!scene->has_entity(owner)) {
        return;
    }
    restore_preview(context);
    struct PosedTarget {
        EntityHandle entity{};
        Vec3 position{};
        Quat rotation{};
        Vec3 scale{animation_default_scale};
    };
    std::vector<PosedTarget> targets;
    for (const AnimationTrack& track : clip_.tracks) {
        if (!track.enabled || track.kind == AnimationTrackKind::Event ||
            track.keys.empty()) {
            continue;
        }
        const EntityHandle target =
            track.target.empty() ? owner
                                 : scene->find_entity(owner, track.target);
        if (!scene->has_entity(target)) {
            continue;
        }
        if (track.kind == AnimationTrackKind::Active) {
            scene->set_entity_active(
                target, sample_animation_flag(track, playhead_, true));
        } else {
            PosedTarget* found = nullptr;
            for (PosedTarget& candidate : targets) {
                if (candidate.entity == target) {
                    found = &candidate;
                    break;
                }
            }
            if (found == nullptr) {
                const Transform pose = scene->entity(target).transform();
                targets.push_back(PosedTarget{target, pose.origin,
                                              basis_rotation(pose.basis),
                                              basis_scale(pose.basis)});
                found = &targets.back();
            }
            switch (track.kind) {
            case AnimationTrackKind::Position:
                found->position =
                    sample_animation_vector(track, playhead_, found->position);
                break;
            case AnimationTrackKind::Rotation:
                found->rotation = sample_animation_rotation(track, playhead_,
                                                            found->rotation);
                break;
            case AnimationTrackKind::Scale:
                found->scale =
                    sample_animation_vector(track, playhead_, found->scale);
                break;
            case AnimationTrackKind::Active:
            case AnimationTrackKind::Event:
                break;
            }
        }
        const Guid posed = context.preview.node_for(target);
        if (posed.valid() && std::ranges::find(posed_, posed) == posed_.end()) {
            posed_.push_back(posed);
        }
    }
    for (const PosedTarget& target : targets) {
        scene->set_entity_transform(
            target.entity,
            Transform{basis_from_rotation_scale(target.rotation, target.scale),
                      target.position});
    }
}

void AnimationPanel::restore_preview(EditorContext& context) {
    Scene* scene = context.scene;
    const Document* document = context.document();
    if (scene != nullptr && document != nullptr) {
        for (const Guid node : posed_) {
            context.preview.sync_node(*scene, *document, node);
        }
    }
    posed_.clear();
}

void AnimationPanel::draw_toolbar(EditorContext& context) {
    if (ImGui::Button("|<")) {
        playhead_ = 0.0F;
    }
    ImGui::SameLine();
    if (ImGui::Button("<|")) {
        playhead_ = snapped(playhead_ - std::max(clip_.step_seconds, 0.001F));
    }
    ImGui::SameLine();
    if (ImGui::Button(playback_.playing ? "Pause" : "Play")) {
        playback_.playing = !playback_.playing;
    }
    ImGui::SameLine();
    if (ImGui::Button("Stop")) {
        playback_.playing = false;
        playhead_ = 0.0F;
        playback_.direction = 1.0F;
        restore_preview(context);
    }
    ImGui::SameLine();
    if (ImGui::Button("|>")) {
        playhead_ = snapped(playhead_ + std::max(clip_.step_seconds, 0.001F));
    }
    ImGui::SameLine();
    if (ImGui::Button(">|")) {
        playhead_ = clip_.duration_seconds;
    }

    ImGui::SameLine();
    ImGui::SetNextItemWidth(96.0F);
    float position = playhead_;
    if (ImGui::DragFloat("##time", &position, 0.01F, 0.0F,
                         clip_.duration_seconds, "%.3fs")) {
        playhead_ = std::clamp(position, 0.0F, clip_.duration_seconds);
        playback_.playing = false;
    }

    ImGui::SameLine();
    ImGui::Checkbox("Snap", &snap_);
    ImGui::SameLine();
    ImGui::SetNextItemWidth(72.0F);
    if (ImGui::DragFloat("##step", &clip_.step_seconds, 0.001F, 0.001F, 1.0F,
                         "%.3f")) {
        dirty_ = true;
    }

    ImGui::SameLine();
    ImGui::SetNextItemWidth(120.0F);
    ImGui::SliderFloat("##zoom", &zoom_, 0.25F, 16.0F, "%.2fx");

    ImGui::SameLine();
    ImGui::TextUnformatted(relative_.c_str());
    if (dirty_) {
        ImGui::SameLine();
        ImGui::TextColored(to_vec4(palette().warning), "*");
    }
    ImGui::SameLine();
    if (ImGui::Button("Save")) {
        save(context);
    }
    ImGui::SameLine();
    if (ImGui::Button("Revert")) {
        load(context, relative_);
    }
    ImGui::SameLine();
    ImGui::BeginDisabled(clip_.tracks.empty());
    if (ImGui::Button("Key all tracks")) {
        for (std::size_t index = 0; index < clip_.tracks.size(); ++index) {
            insert_key(context, KeySlot{index, playhead_});
        }
    }
    ImGui::EndDisabled();
    if (ImGui::IsItemHovered() && !clip_.tracks.empty()) {
        ImGui::SetTooltip(
            "Key every track at the playhead from the selected entity");
    }

    if (begin_property_table("animation_clip")) {
        if (property_text("Name", clip_.name)) {
            dirty_ = true;
        }
        if (property_float("Duration", clip_.duration_seconds, 0.05F, 0.05F,
                           600.0F)) {
            dirty_ = true;
        }
        int loop = static_cast<int>(clip_.loop);
        if (property_combo("Loop", loop, loop_labels)) {
            clip_.loop = static_cast<AnimationLoopMode>(loop);
            dirty_ = true;
        }
        end_property_table();
    }
}

void AnimationPanel::draw_ruler(const TimelineLane& lane, float height) {
    ImDrawList* list = ImGui::GetWindowDrawList();
    const ImVec2 top_left{lane.left, ImGui::GetCursorScreenPos().y};
    const ImVec2 bottom_right{lane.right, top_left.y + height};
    list->AddRectFilled(top_left, bottom_right, palette().title_bar);

    const float spacing = tick_spacing(lane.pixels_per_second);
    const float first = std::floor(lane.seconds_at_left / spacing) * spacing;
    const float last = lane.seconds_at(lane.right);
    const auto ticks =
        static_cast<int>(std::ceil((last - first) / spacing)) + 1;
    for (int tick = 0; tick < ticks; ++tick) {
        const float at = first + (static_cast<float>(tick) * spacing);
        const float x = lane.x_of(at);
        if (x < lane.left - 1.0F || x > lane.right) {
            continue;
        }
        list->AddLine(ImVec2{x, top_left.y + 9.0F}, ImVec2{x, bottom_right.y},
                      palette().border, 1.0F);
        const std::string label = time_text(at);
        list->AddText(ImVec2{x + 4.0F, top_left.y + 4.0F},
                      palette().text_secondary, label.c_str());
    }
    const float end = lane.x_of(clip_.duration_seconds);
    if (end > lane.left && end < lane.right) {
        list->AddLine(ImVec2{end, top_left.y}, ImVec2{end, bottom_right.y},
                      palette().text_disabled, 1.0F);
    }

    ImGui::SetCursorScreenPos(top_left);
    ImGui::InvisibleButton(
        "##ruler", ImVec2{std::max(lane.right - lane.left, 1.0F), height});
    if (ImGui::IsItemActive()) {
        playhead_ = snapped(lane.seconds_at(ImGui::GetIO().MousePos.x));
        playback_.playing = false;
    }
}

void AnimationPanel::draw_track_header(EditorContext& context,
                                       std::size_t index) {
    AnimationTrack& track = clip_.tracks[index];
    ImGui::PushID(static_cast<int>(index));
    if (ImGui::Checkbox("##enabled", &track.enabled)) {
        dirty_ = true;
    }
    ImGui::SameLine();
    if (ImGui::SmallButton("+Key")) {
        insert_key(context, KeySlot{index, playhead_});
    }
    if (ImGui::IsItemHovered()) {
        ImGui::SetTooltip("Key this track at the playhead");
    }
    ImGui::SameLine();
    ImDrawList* list = ImGui::GetWindowDrawList();
    const ImVec2 dot = ImGui::GetCursorScreenPos();
    draw_diamond(list, ImVec2{dot.x + 7.0F, dot.y + (row_height * 0.35F)}, 5.0F,
                 DiamondStyle{track_color(track.kind), palette().border});
    ImGui::Dummy(ImVec2{18.0F, row_height * 0.6F});
    ImGui::SameLine();
    const std::string label =
        std::string{animation_track_kind_key(track.kind)} + "  " +
        (track.target.empty() ? std::string{"(player)"} : track.target);
    ImGui::TextUnformatted(label.c_str());
    if (ImGui::BeginPopupContextItem("##track_menu")) {
        if (ImGui::MenuItem("Key at playhead")) {
            insert_key(context, KeySlot{index, playhead_});
        }
        int interpolation = static_cast<int>(track.interpolation);
        ImGui::SetNextItemWidth(140.0F);
        if (ImGui::Combo("Interpolation", &interpolation,
                         interpolation_labels.data(),
                         static_cast<int>(interpolation_labels.size()))) {
            track.interpolation =
                static_cast<AnimationInterpolation>(interpolation);
            dirty_ = true;
        }
        std::array<char, 96> target{};
        std::snprintf(target.data(), target.size(), "%s", track.target.c_str());
        ImGui::SetNextItemWidth(180.0F);
        if (ImGui::InputText("Target", target.data(), target.size())) {
            track.target = target.data();
            dirty_ = true;
        }
        ImGui::Separator();
        if (ImGui::MenuItem("Remove track")) {
            clip_.tracks.erase(clip_.tracks.begin() +
                               static_cast<std::ptrdiff_t>(index));
            selected_ = KeyRef{};
            dragging_ = KeyRef{};
            dirty_ = true;
        }
        ImGui::EndPopup();
    }
    ImGui::PopID();
}

void AnimationPanel::draw_track(EditorContext& context, std::size_t index,
                                const TimelineLane& lane, float height) {
    if (index >= clip_.tracks.size()) {
        return;
    }
    AnimationTrack& track = clip_.tracks[index];
    ImDrawList* list = ImGui::GetWindowDrawList();
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    const ImVec2 corner{lane.right, origin.y + height};
    list->AddRectFilled(ImVec2{lane.left, origin.y}, corner,
                        index % 2 == 0 ? palette().panel_background
                                       : palette().window_background);
    list->AddLine(ImVec2{lane.left, corner.y}, corner, palette().border, 1.0F);

    const float middle = origin.y + (height * 0.5F);
    const ImU32 color = track_color(track.kind);
    for (std::size_t key = 0; key + 1 < track.keys.size(); ++key) {
        const float from = lane.x_of(track.keys[key].time);
        const float to = lane.x_of(track.keys[key + 1].time);
        if (to < lane.left || from > lane.right) {
            continue;
        }
        list->AddLine(ImVec2{std::max(from, lane.left), middle},
                      ImVec2{std::min(to, lane.right), middle}, color, 2.0F);
    }

    ImGui::PushID(static_cast<int>(index));
    ImGui::SetCursorScreenPos(ImVec2{lane.left, origin.y});
    ImGui::InvisibleButton(
        "##lane", ImVec2{std::max(lane.right - lane.left, 1.0F), height});
    const bool hovered = ImGui::IsItemHovered();
    const ImVec2 mouse = ImGui::GetIO().MousePos;

    std::size_t nearest = track.keys.size();
    float nearest_distance = key_radius * 2.0F;
    for (std::size_t key = 0; key < track.keys.size(); ++key) {
        const float distance =
            std::abs(lane.x_of(track.keys[key].time) - mouse.x);
        if (distance < nearest_distance) {
            nearest = key;
            nearest_distance = distance;
        }
    }

    if (hovered && ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left) &&
        nearest >= track.keys.size()) {
        insert_key(context, KeySlot{index, lane.seconds_at(mouse.x)});
    } else if (hovered && ImGui::IsMouseClicked(ImGuiMouseButton_Left) &&
               nearest < track.keys.size()) {
        selected_ = KeyRef{index, nearest, true};
        dragging_ = selected_;
        playhead_ = track.keys[nearest].time;
        playback_.playing = false;
    }
    if (hovered && ImGui::IsMouseClicked(ImGuiMouseButton_Right) &&
        nearest < track.keys.size()) {
        selected_ = KeyRef{index, nearest, true};
        ImGui::OpenPopup("##key_menu");
    }
    if (ImGui::BeginPopup("##key_menu")) {
        if (ImGui::MenuItem("Delete key")) {
            erase_selected();
        }
        if (ImGui::MenuItem("Key at playhead")) {
            insert_key(context, KeySlot{index, playhead_});
        }
        ImGui::EndPopup();
    }
    if (dragging_.valid && dragging_.track == index &&
        dragging_.key < track.keys.size()) {
        if (ImGui::IsMouseDragging(ImGuiMouseButton_Left)) {
            AnimationKey moved = track.keys[dragging_.key];
            moved.time = snapped(lane.seconds_at(mouse.x));
            track.keys.erase(track.keys.begin() +
                             static_cast<std::ptrdiff_t>(dragging_.key));
            dragging_.key = set_animation_key(track, std::move(moved));
            selected_ = dragging_;
            playhead_ = track.keys[dragging_.key].time;
            dirty_ = true;
        }
        if (ImGui::IsMouseReleased(ImGuiMouseButton_Left)) {
            dragging_ = KeyRef{};
        }
    }

    for (std::size_t key = 0; key < track.keys.size(); ++key) {
        const float x = lane.x_of(track.keys[key].time);
        if (x < lane.left - key_radius || x > lane.right + key_radius) {
            continue;
        }
        const bool chosen =
            selected_.valid && selected_.track == index && selected_.key == key;
        draw_diamond(list, ImVec2{x, middle},
                     chosen ? key_radius + 1.5F : key_radius,
                     DiamondStyle{chosen ? palette().accent : color,
                                  chosen ? palette().text : palette().border});
    }
    ImGui::PopID();
}

void AnimationPanel::draw_markers(const TimelineLane& lane, float top,
                                  float height) {
    ImDrawList* list = ImGui::GetWindowDrawList();
    for (const AnimationMarker& marker : clip_.markers) {
        const float x = lane.x_of(marker.time);
        if (x < lane.left || x > lane.right) {
            continue;
        }
        list->AddLine(ImVec2{x, top}, ImVec2{x, top + height}, palette().axis_y,
                      1.0F);
        list->AddText(ImVec2{x + 3.0F, top + height - 14.0F}, palette().axis_y,
                      marker.name.c_str());
    }
}

void AnimationPanel::draw_marker_list() {
    ImGui::SeparatorText("Markers");
    ImGui::SetNextItemWidth(160.0F);
    std::array<char, 64> name{};
    std::snprintf(name.data(), name.size(), "%s", marker_name_.c_str());
    if (ImGui::InputTextWithHint("##marker_name", "marker name", name.data(),
                                 name.size())) {
        marker_name_ = name.data();
    }
    ImGui::SameLine();
    ImGui::BeginDisabled(marker_name_.empty());
    if (ImGui::Button("Mark playhead")) {
        set_animation_marker(clip_,
                             AnimationMarker{marker_name_, snapped(playhead_)});
        marker_name_.clear();
        dirty_ = true;
    }
    ImGui::EndDisabled();
    for (std::size_t index = 0; index < clip_.markers.size(); ++index) {
        AnimationMarker& marker = clip_.markers[index];
        ImGui::PushID(static_cast<int>(index));
        if (ImGui::SmallButton("Go")) {
            playhead_ = marker.time;
            playback_.playing = false;
        }
        ImGui::SameLine();
        if (ImGui::SmallButton("X")) {
            static_cast<void>(erase_animation_marker(clip_, marker.name));
            dirty_ = true;
            ImGui::PopID();
            break;
        }
        ImGui::SameLine();
        ImGui::SetNextItemWidth(72.0F);
        float time = marker.time;
        if (ImGui::DragFloat("##time", &time, 0.01F, 0.0F,
                             clip_.duration_seconds, "%.2fs")) {
            marker.time = snapped(time);
            sort_animation_markers(clip_);
            dirty_ = true;
        }
        ImGui::SameLine();
        ImGui::TextUnformatted(marker.name.c_str());
        ImGui::PopID();
    }
}

void AnimationPanel::draw_playhead(const TimelineLane& lane, float top,
                                   float bottom) const {
    const float x = lane.x_of(playhead_);
    if (x < lane.left || x > lane.right) {
        return;
    }
    ImDrawList* list = ImGui::GetWindowDrawList();
    list->AddLine(ImVec2{x, top}, ImVec2{x, bottom}, palette().accent, 2.0F);
    list->AddTriangleFilled(ImVec2{x - 5.0F, top}, ImVec2{x + 5.0F, top},
                            ImVec2{x, top + 8.0F}, palette().accent);
}

void AnimationPanel::draw_selected_key(EditorContext& context) {
    if (!selected_.valid || selected_.track >= clip_.tracks.size()) {
        return;
    }
    AnimationTrack& track = clip_.tracks[selected_.track];
    if (selected_.key >= track.keys.size()) {
        selected_ = KeyRef{};
        return;
    }
    AnimationKey& key = track.keys[selected_.key];
    ImGui::SeparatorText("Key");
    bool retimed = false;
    if (begin_property_table("animation_key")) {
        float time = key.time;
        if (property_float("Time", time, 0.01F, 0.0F, clip_.duration_seconds)) {
            AnimationKey moved = key;
            moved.time = snapped(time);
            track.keys.erase(track.keys.begin() +
                             static_cast<std::ptrdiff_t>(selected_.key));
            selected_.key = set_animation_key(track, std::move(moved));
            playhead_ = track.keys[selected_.key].time;
            dirty_ = true;
            retimed = true;
        }
        if (!retimed) {
            switch (track.kind) {
            case AnimationTrackKind::Position:
                if (property_vector("Position", key.vector, 0.01F)) {
                    dirty_ = true;
                }
                break;
            case AnimationTrackKind::Rotation: {
                Vec3 euler = authoring::euler_degrees_from_basis(
                    basis_from_quat(key.rotation));
                if (property_rotation("Rotation", euler)) {
                    key.rotation = quat_from_basis(
                        authoring::basis_from_euler_degrees(euler));
                    dirty_ = true;
                }
                break;
            }
            case AnimationTrackKind::Scale:
                if (property_vector("Scale", key.vector, 0.01F)) {
                    dirty_ = true;
                }
                break;
            case AnimationTrackKind::Active:
                if (property_checkbox("Active", key.flag)) {
                    dirty_ = true;
                }
                break;
            case AnimationTrackKind::Event:
                if (property_text("Event", key.event)) {
                    dirty_ = true;
                }
                break;
            }
            if (track.kind != AnimationTrackKind::Event) {
                int transition = static_cast<int>(key.easing.transition);
                if (property_combo("Transition", transition,
                                   transition_labels)) {
                    key.easing.transition =
                        static_cast<AnimationTransition>(transition);
                    dirty_ = true;
                }
                int ease = static_cast<int>(key.easing.ease);
                if (property_combo("Ease", ease, ease_labels)) {
                    key.easing.ease = static_cast<AnimationEase>(ease);
                    dirty_ = true;
                }
            }
        }
        end_property_table();
    }
    if (ImGui::Button("Delete key")) {
        erase_selected();
    }
    ImGui::SameLine();
    if (ImGui::Button("Key from selection")) {
        insert_key(context, KeySlot{selected_.track, playhead_});
    }
}

void AnimationPanel::draw_timeline(EditorContext& context) {
    if (ImGui::Button("+ Add Track")) {
        ImGui::OpenPopup("##add_track");
    }
    ImGui::SameLine();
    ImGui::TextDisabled(
        "double-click a lane to key it, drag keys to retime, Delete removes");
    if (ImGui::BeginPopup("##add_track")) {
        for (std::size_t kind = 0; kind < kind_labels.size(); ++kind) {
            if (ImGui::MenuItem(kind_labels[kind])) {
                AnimationTrack track;
                track.kind = static_cast<AnimationTrackKind>(kind);
                clip_.tracks.push_back(std::move(track));
                dirty_ = true;
            }
        }
        ImGui::EndPopup();
    }

    const float available = ImGui::GetContentRegionAvail().x;
    const float lane_width = std::max(available - header_width, 96.0F);
    const float visible_seconds =
        std::max(clip_.duration_seconds / std::max(zoom_, 0.01F),
                 minimum_visible_seconds);
    const float start = ImGui::GetCursorScreenPos().x;

    TimelineLane lane;
    lane.left = start + header_width;
    lane.right = lane.left + lane_width;
    lane.seconds_at_left = scroll_seconds_;
    lane.pixels_per_second = lane_width / visible_seconds;

    const float ruler_top = ImGui::GetCursorScreenPos().y;
    const ImVec2 mouse = ImGui::GetIO().MousePos;
    const bool over_lane =
        ImGui::IsWindowHovered(ImGuiHoveredFlags_ChildWindows) &&
        mouse.x >= lane.left && mouse.x <= lane.right;
    const float wheel = ImGui::GetIO().MouseWheel;
    if (over_lane && wheel != 0.0F) {
        if (ImGui::GetIO().KeyCtrl) {
            const float pivot = lane.seconds_at(mouse.x);
            zoom_ = std::clamp(zoom_ * (wheel > 0.0F ? 1.2F : 1.0F / 1.2F),
                               0.25F, 16.0F);
            const float widened =
                std::max(clip_.duration_seconds / std::max(zoom_, 0.01F),
                         minimum_visible_seconds);
            lane.pixels_per_second = lane_width / widened;
            scroll_seconds_ = pivot - ((mouse.x - lane.left) /
                                       std::max(lane.pixels_per_second, 0.01F));
        } else {
            scroll_seconds_ -= wheel * (visible_seconds * 0.15F);
        }
    }
    if (playback_.playing) {
        const float shown =
            lane_width / std::max(lane.pixels_per_second, 0.01F);
        if (playhead_ > scroll_seconds_ + shown) {
            scroll_seconds_ = playhead_ - (shown * 0.9F);
        } else if (playhead_ < scroll_seconds_) {
            scroll_seconds_ = playhead_;
        }
    }
    scroll_seconds_ = std::clamp(
        scroll_seconds_, 0.0F,
        std::max(clip_.duration_seconds -
                     (lane_width / std::max(lane.pixels_per_second, 0.01F)),
                 0.0F));
    lane.seconds_at_left = scroll_seconds_;

    draw_ruler(lane, ruler_height);
    ImGui::SetCursorScreenPos(ImVec2{start, ruler_top + ruler_height});

    for (std::size_t index = 0; index < clip_.tracks.size(); ++index) {
        const float row_top = ImGui::GetCursorScreenPos().y;
        draw_track_header(context, index);
        ImGui::SetCursorScreenPos(ImVec2{lane.left, row_top});
        draw_track(context, index, lane, row_height);
        ImGui::SetCursorScreenPos(ImVec2{start, row_top + row_height});
        if (index >= clip_.tracks.size()) {
            break;
        }
    }
    const float bottom = ImGui::GetCursorScreenPos().y;
    draw_markers(lane, ruler_top, std::max(bottom - ruler_top, ruler_height));
    draw_playhead(lane, ruler_top, std::max(bottom, ruler_top + ruler_height));

    if (ImGui::IsWindowHovered(ImGuiHoveredFlags_RootAndChildWindows) &&
        ImGui::IsKeyPressed(ImGuiKey_Delete)) {
        erase_selected();
    }
}

void AnimationPanel::draw(EditorContext& context) {
    panel_visible() = &visible_;
    if (!requested().empty()) {
        load(context, requested());
        requested().clear();
        ImGui::SetWindowFocus();
    }
    if (relative_.empty()) {
        ImGui::TextUnformatted(
            error_.empty() ? "Double-click a .anim clip in the Project panel."
                           : error_.c_str());
        return;
    }

    advance(ImGui::GetIO().DeltaTime);
    poll_save(context);
    draw_toolbar(context);
    ImGui::Separator();
    draw_timeline(context);
    draw_selected_key(context);
    draw_marker_list();
    for (const std::string& problem : validate_animation_clip(clip_)) {
        ImGui::TextColored(to_vec4(palette().error), "%s", problem.c_str());
    }
    apply_preview(context);
}

} // namespace voxel::editor
