#include "subsystems/animation/animation_timeline.hpp"

#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"

#include <algorithm>
#include <array>
#include <cstdio>
#include <exception>
#include <imgui.h>
#include <string>
#include <utility>
#include <voxel/asset_library.hpp>

namespace voxel::editor {
namespace {

std::string& requested() {
    static std::string wanted;
    return wanted;
}

constexpr std::array<const char*, 3> loop_labels{"None", "Linear", "Ping-pong"};
constexpr std::array<const char*, 4> kind_labels{"Position", "Rotation",
                                                 "Active", "Event"};
constexpr std::array<const char*, 2> interpolation_labels{"Nearest", "Linear"};

[[nodiscard]] std::string key_label(const AnimationTrack& track,
                                    const AnimationKey& key) {
    std::array<char, 96> text{};
    switch (track.kind) {
    case AnimationTrackKind::Position:
        std::snprintf(text.data(), text.size(), "%.3fs  %.2f, %.2f, %.2f",
                      static_cast<double>(key.time),
                      static_cast<double>(key.vector.x),
                      static_cast<double>(key.vector.y),
                      static_cast<double>(key.vector.z));
        break;
    case AnimationTrackKind::Rotation:
        std::snprintf(text.data(), text.size(), "%.3fs  %.2f, %.2f, %.2f, %.2f",
                      static_cast<double>(key.time),
                      static_cast<double>(key.rotation.x),
                      static_cast<double>(key.rotation.y),
                      static_cast<double>(key.rotation.z),
                      static_cast<double>(key.rotation.w));
        break;
    case AnimationTrackKind::Active:
        std::snprintf(text.data(), text.size(), "%.3fs  %s",
                      static_cast<double>(key.time),
                      key.flag ? "active" : "inactive");
        break;
    case AnimationTrackKind::Event:
        std::snprintf(text.data(), text.size(), "%.3fs  %s",
                      static_cast<double>(key.time), key.event.c_str());
        break;
    }
    return std::string{text.data()};
}

[[nodiscard]] Guid selected_node(EditorContext& context) {
    const Document* document = context.document();
    return document == nullptr ? Guid{} : document->selection().primary();
}

} // namespace

void open_animation_clip(const std::string& relative) {
    requested() = relative;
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
    return &visible_;
}

void AnimationPanel::load(EditorContext& context, const std::string& relative) {
    error_.clear();
    dirty_ = false;
    playhead_ = 0.0F;
    selected_track_ = 0;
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

void AnimationPanel::draw_transport(EditorContext& context) {
    ImGui::TextUnformatted(relative_.c_str());
    if (dirty_) {
        ImGui::SameLine();
        ImGui::TextColored(to_vec4(palette().warning), "*");
    }
    if (ImGui::Button("Save")) {
        save(context);
    }
    ImGui::SameLine();
    if (ImGui::Button("Revert")) {
        load(context, relative_);
    }

    if (begin_property_table("animation_clip")) {
        if (property_text("Name", clip_.name)) {
            dirty_ = true;
        }
        if (property_float("Duration", clip_.duration_seconds, 0.01F, 0.01F,
                           600.0F)) {
            dirty_ = true;
        }
        int loop = static_cast<int>(clip_.loop);
        if (property_combo("Loop", loop, loop_labels)) {
            clip_.loop = static_cast<AnimationLoopMode>(loop);
            dirty_ = true;
        }
        if (property_float("Step", clip_.step_seconds, 0.001F, 0.001F, 1.0F)) {
            dirty_ = true;
        }
        end_property_table();
    }

    ImGui::SetNextItemWidth(-1.0F);
    if (ImGui::SliderFloat("##playhead", &playhead_, 0.0F,
                           std::max(clip_.duration_seconds, 0.01F), "%.3fs")) {
        playhead_ = std::clamp(playhead_, 0.0F, clip_.duration_seconds);
    }
    if (ImGui::Button("Snap")) {
        const float step = std::max(clip_.step_seconds, 0.001F);
        playhead_ = std::round(playhead_ / step) * step;
    }
    ImGui::SameLine();
    if (ImGui::Button("Start")) {
        playhead_ = 0.0F;
    }
    ImGui::SameLine();
    if (ImGui::Button("End")) {
        playhead_ = clip_.duration_seconds;
    }
}

void AnimationPanel::key_from_selection(EditorContext& context,
                                        AnimationTrack& track) {
    const Document* document = context.document();
    const Guid node = selected_node(context);
    if (document == nullptr || !node.valid()) {
        context.console.error("Select an entity to key from");
        return;
    }
    const EntityRecord* record = find_entity(document->content(), node);
    if (record == nullptr) {
        context.console.error("Select an entity to key from");
        return;
    }
    AnimationKey key;
    key.time = std::clamp(playhead_, 0.0F, clip_.duration_seconds);
    switch (track.kind) {
    case AnimationTrackKind::Position:
        key.vector = record->transform.origin;
        break;
    case AnimationTrackKind::Rotation:
        key.rotation = quat_from_basis(record->transform.basis);
        break;
    case AnimationTrackKind::Active:
        key.flag = record->active;
        break;
    case AnimationTrackKind::Event:
        key.event = "event";
        break;
    }
    static_cast<void>(set_animation_key(track, std::move(key)));
    dirty_ = true;
}

void AnimationPanel::apply_pose(EditorContext& context,
                                const AnimationTrack& track) const {
    const Guid node = selected_node(context);
    if (!node.valid()) {
        context.console.error("Select an entity to pose");
        return;
    }
    EntityEdit edit{context, node};
    if (!edit.valid()) {
        return;
    }
    switch (track.kind) {
    case AnimationTrackKind::Position:
        edit.value().transform.origin = sample_animation_vector(
            track, playhead_, edit.value().transform.origin);
        break;
    case AnimationTrackKind::Rotation:
        edit.value().transform.basis =
            basis_from_quat(sample_animation_rotation(
                track, playhead_,
                quat_from_basis(edit.value().transform.basis)));
        break;
    case AnimationTrackKind::Active:
        edit.value().active =
            sample_animation_flag(track, playhead_, edit.value().active);
        break;
    case AnimationTrackKind::Event:
        return;
    }
    edit.commit("Pose From Clip", DocumentChange::Node);
}

void AnimationPanel::draw_keys(AnimationTrack& track, std::size_t index) {
    std::size_t remove = track.keys.size();
    for (std::size_t key = 0; key < track.keys.size(); ++key) {
        ImGui::PushID(static_cast<int>(key));
        const std::string label = key_label(track, track.keys[key]);
        if (ImGui::Selectable(label.c_str())) {
            playhead_ = track.keys[key].time;
            selected_track_ = index;
        }
        if (track.kind == AnimationTrackKind::Event) {
            ImGui::SetNextItemWidth(-60.0F);
            if (property_text("##event", track.keys[key].event)) {
                dirty_ = true;
            }
            ImGui::SameLine();
        }
        if (ImGui::SmallButton("Remove")) {
            remove = key;
        }
        ImGui::PopID();
    }
    if (remove < track.keys.size()) {
        track.keys.erase(track.keys.begin() +
                         static_cast<std::ptrdiff_t>(remove));
        dirty_ = true;
    }
}

void AnimationPanel::draw_tracks(EditorContext& context) {
    ImGui::SeparatorText("Tracks");
    std::size_t remove = clip_.tracks.size();
    for (std::size_t index = 0; index < clip_.tracks.size(); ++index) {
        AnimationTrack& track = clip_.tracks[index];
        ImGui::PushID(static_cast<int>(index));
        const std::string header =
            std::string{animation_track_kind_key(track.kind)} + "  " +
            (track.target.empty() ? std::string{"(this entity)"}
                                  : track.target);
        if (ImGui::CollapsingHeader(header.c_str(),
                                    ImGuiTreeNodeFlags_DefaultOpen)) {
            if (begin_property_table("track")) {
                int kind = static_cast<int>(track.kind);
                if (property_combo("Kind", kind, kind_labels)) {
                    track.kind = static_cast<AnimationTrackKind>(kind);
                    track.keys.clear();
                    dirty_ = true;
                }
                if (property_text("Target", track.target)) {
                    dirty_ = true;
                }
                int interpolation = static_cast<int>(track.interpolation);
                if (property_combo("Interpolation", interpolation,
                                   interpolation_labels)) {
                    track.interpolation =
                        static_cast<AnimationInterpolation>(interpolation);
                    dirty_ = true;
                }
                if (property_checkbox("Enabled", track.enabled)) {
                    dirty_ = true;
                }
                end_property_table();
            }
            if (ImGui::Button("Key from selection")) {
                key_from_selection(context, track);
            }
            ImGui::SameLine();
            ImGui::BeginDisabled(track.kind == AnimationTrackKind::Event);
            if (ImGui::Button("Pose selection")) {
                apply_pose(context, track);
            }
            ImGui::EndDisabled();
            ImGui::SameLine();
            if (ImGui::Button("Remove track")) {
                remove = index;
            }
            draw_keys(track, index);
        }
        ImGui::PopID();
    }
    if (remove < clip_.tracks.size()) {
        clip_.tracks.erase(clip_.tracks.begin() +
                           static_cast<std::ptrdiff_t>(remove));
        dirty_ = true;
    }
    if (ImGui::Button("Add track")) {
        clip_.tracks.push_back(AnimationTrack{});
        dirty_ = true;
    }
}

void AnimationPanel::draw(EditorContext& context) {
    if (!requested().empty()) {
        load(context, requested());
        requested().clear();
        visible_ = true;
    }
    if (relative_.empty()) {
        ImGui::TextUnformatted(
            error_.empty() ? "Double-click a .anim clip in the Project panel."
                           : error_.c_str());
        return;
    }
    draw_transport(context);
    draw_tracks(context);
    for (const std::string& problem : validate_animation_clip(clip_)) {
        ImGui::TextColored(to_vec4(palette().error), "%s", problem.c_str());
    }
}

} // namespace voxel::editor
