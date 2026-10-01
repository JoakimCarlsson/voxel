#include "subsystems/animation/animation_inspector.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "panels/property_table.hpp"
#include "subsystems/animation/animation_timeline.hpp"

#include <imgui.h>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_library.hpp>

namespace voxel::editor {
namespace {

/**
 * @brief Reads the display name of an animation clip asset.
 * @param context Editor state providing the asset library.
 * @param reference Clip reference.
 * @return The clip name, or empty when the reference cannot be resolved or
 * loaded.
 */
[[nodiscard]] std::string clip_name(EditorContext& context,
                                    const AssetReference& reference) {
    const std::string path =
        reference.asset.valid()
            ? context.assets.index().path_for(reference.asset)
            : std::string{};
    if (path.empty()) {
        return {};
    }
    try {
        return context.assets.animation_clip(path).name;
    } catch (const std::exception&) {
        return {};
    }
}

/** Inspector for animation player components, listing their clips with edit
 * buttons. */
class AnimationPlayerInspector final : public InspectorContribution {
  public:
    /** @brief Returns the animation player component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::animation_player;
    }

    /**
     * @brief Draws the schema rows and the clip list; Edit opens a clip in the
     * Animation panel.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::animation_player);
        if (record == nullptr || type == nullptr) {
            return;
        }
        if (begin_property_table("animation_player")) {
            for (const PropertyDescriptor& descriptor : type->properties) {
                for (PropertyEntry& entry : record->properties) {
                    if (entry.key != descriptor.key) {
                        continue;
                    }
                    if (property_value_row(context, descriptor, entry.value)) {
                        edit.track("Animation Player",
                                   DocumentChange::Structure);
                    }
                }
            }
            end_property_table();
        }

        const PropertyValue* clips = record->find("clips");
        if (clips == nullptr) {
            return;
        }
        ImGui::SeparatorText("Clips");
        for (const PropertyValue& item : clips->items) {
            const std::string path =
                item.asset.asset.valid()
                    ? context.assets.index().path_for(item.asset.asset)
                    : std::string{};
            if (path.empty()) {
                ImGui::TextUnformatted(
                    item.asset.last_known_path.empty()
                        ? "(no clip)"
                        : item.asset.last_known_path.c_str());
                continue;
            }
            std::string label = clip_name(context, item.asset);
            if (label.empty()) {
                label = path;
            } else {
                label.append("  (").append(path).append(")");
            }
            ImGui::PushID(path.c_str());
            ImGui::TextUnformatted(label.c_str());
            ImGui::SameLine();
            if (ImGui::SmallButton("Edit")) {
                open_animation_clip(path);
            }
            ImGui::PopID();
        }
    }
};

} // namespace

void register_animation_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<AnimationPlayerInspector>());
    registry.add_panel(std::make_unique<AnimationPanel>());
}

} // namespace voxel::editor
