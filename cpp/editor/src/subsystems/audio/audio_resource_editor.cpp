#include "subsystems/audio/audio_resource_editor.hpp"

#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "subsystems/audio/audio_preview.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <imgui.h>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/audio_clip.hpp>

namespace voxel::editor {
namespace {

/** @brief Returns the storage for the pending resource request. */
std::string& requested() {
    static std::string wanted;
    return wanted;
}

constexpr const char* asset_payload = "voxel.editor.asset";

constexpr std::array<const char*, 3> mode_labels{"Sequential", "Shuffle",
                                                 "Random"};

} // namespace

void open_audio_resource(const std::string& relative) {
    requested() = relative;
}

const std::string& requested_audio_resource() noexcept {
    return requested();
}

std::string AudioResourcePanel::id() const {
    return "audio_resource";
}

std::string AudioResourcePanel::title() const {
    return "Audio Resource";
}

bool* AudioResourcePanel::visible() noexcept {
    return &visible_;
}

void AudioResourcePanel::load(EditorContext& context,
                              const std::string& relative) {
    error_.clear();
    dirty_ = false;
    relative_ = relative;
    asset_ = AudioResourceAsset{};
    try {
        asset_ = load_audio_resource(context.assets.root() / relative);
    } catch (const std::exception& problem) {
        error_ = problem.what();
        relative_.clear();
    }
}

void AudioResourcePanel::save(EditorContext& context) {
    if (relative_.empty()) {
        return;
    }
    try {
        static_cast<void>(
            save_audio_resource(asset_, context.assets.root() / relative_,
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

void AudioResourcePanel::draw(EditorContext& context) {
    if (!requested().empty()) {
        load(context, requested());
        requested().clear();
        visible_ = true;
    }
    if (relative_.empty()) {
        ImGui::TextUnformatted(
            error_.empty()
                ? "Double-click a .audio resource in the Project panel."
                : error_.c_str());
        return;
    }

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
    ImGui::SameLine();
    if (ImGui::Button("Preview")) {
        audio_preview().play(context, relative_);
    }
    ImGui::SameLine();
    if (ImGui::Button("Stop")) {
        audio_preview().stop();
    }

    if (begin_property_table("audio_resource_settings")) {
        int mode = static_cast<int>(asset_.mode);
        if (property_combo("Selection", mode, mode_labels)) {
            asset_.mode = static_cast<AudioSelectionMode>(mode);
            dirty_ = true;
        }
        int avoid = static_cast<int>(asset_.avoid_recent);
        property_label("Avoid recent");
        ImGui::PushID("avoid_recent");
        if (ImGui::DragInt("##value", &avoid, 1.0F, 0, 64)) {
            asset_.avoid_recent =
                static_cast<std::uint32_t>(std::max(avoid, 0));
            dirty_ = true;
        }
        ImGui::PopID();
        if (property_float("Gain minimum", asset_.gain.minimum, 0.01F, 0.0F,
                           4.0F)) {
            asset_.gain.maximum =
                std::max(asset_.gain.maximum, asset_.gain.minimum);
            dirty_ = true;
        }
        if (property_float("Gain maximum", asset_.gain.maximum, 0.01F, 0.0F,
                           4.0F)) {
            asset_.gain.minimum =
                std::min(asset_.gain.minimum, asset_.gain.maximum);
            dirty_ = true;
        }
        if (property_float("Pitch minimum", asset_.pitch.minimum, 0.01F, 0.01F,
                           8.0F)) {
            asset_.pitch.maximum =
                std::max(asset_.pitch.maximum, asset_.pitch.minimum);
            dirty_ = true;
        }
        if (property_float("Pitch maximum", asset_.pitch.maximum, 0.01F, 0.01F,
                           8.0F)) {
            asset_.pitch.minimum =
                std::min(asset_.pitch.minimum, asset_.pitch.maximum);
            dirty_ = true;
        }
        end_property_table();
    }

    ImGui::SeparatorText("Entries");
    std::size_t remove = asset_.entries.size();
    std::size_t move_up = asset_.entries.size();
    for (std::size_t index = 0; index < asset_.entries.size(); ++index) {
        AudioResourceEntry& entry = asset_.entries[index];
        ImGui::PushID(static_cast<int>(index));
        const std::string path =
            entry.clip.asset.valid()
                ? context.assets.index().path_for(entry.clip.asset)
                : std::string{};
        const std::string label =
            path.empty() ? (entry.clip.last_known_path.empty()
                                ? std::string{"(no clip)"}
                                : entry.clip.last_known_path + " (missing)")
                         : path;
        ImGui::TextUnformatted(label.c_str());
        if (ImGui::BeginDragDropTarget()) {
            if (const ImGuiPayload* payload =
                    ImGui::AcceptDragDropPayload(asset_payload);
                payload != nullptr && payload->Data != nullptr) {
                const std::string dropped{
                    static_cast<const char*>(payload->Data)};
                const Guid asset = context.assets.index().id_for(dropped);
                if (asset.valid()) {
                    entry.clip = AssetReference{asset, dropped};
                    dirty_ = true;
                }
            }
            ImGui::EndDragDropTarget();
        }
        if (begin_property_table("entry")) {
            if (property_float("Weight", entry.weight, 0.01F, 0.0F, 100.0F)) {
                dirty_ = true;
            }
            if (property_float("Gain", entry.gain, 0.01F, 0.0F, 4.0F)) {
                dirty_ = true;
            }
            end_property_table();
        }
        if (!path.empty() && ImGui::SmallButton("Play")) {
            audio_preview().play(context, path);
        }
        ImGui::SameLine();
        if (index > 0 && ImGui::SmallButton("Move up")) {
            move_up = index;
        }
        ImGui::SameLine();
        if (ImGui::SmallButton("Remove")) {
            remove = index;
        }
        ImGui::Separator();
        ImGui::PopID();
    }
    if (move_up < asset_.entries.size()) {
        std::swap(asset_.entries[move_up], asset_.entries[move_up - 1]);
        dirty_ = true;
    }
    if (remove < asset_.entries.size()) {
        asset_.entries.erase(asset_.entries.begin() +
                             static_cast<std::ptrdiff_t>(remove));
        dirty_ = true;
    }
    if (ImGui::Button("Add entry")) {
        AudioResourceEntry entry;
        entry.id = generate_guid();
        asset_.entries.push_back(entry);
        dirty_ = true;
    }

    for (const std::string& problem : validate_audio_resource(asset_)) {
        ImGui::TextColored(to_vec4(palette().error), "%s", problem.c_str());
    }
}

} // namespace voxel::editor
