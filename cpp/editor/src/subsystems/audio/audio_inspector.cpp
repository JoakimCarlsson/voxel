#include "subsystems/audio/audio_inspector.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/icons.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "run/game_launcher.hpp"
#include "subsystems/audio/audio_preview.hpp"
#include "subsystems/audio/audio_resource_editor.hpp"
#include "viewport/gizmo_draw.hpp"

#include <memory>
#include <string>
#include <string_view>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/audio_world.hpp>

namespace voxel::editor {
namespace {

/** What a source gizmo shows: selected, missing its resource, or muted. */
struct SourceState {
    bool selected{};
    bool missing{};
    bool muted{};
};

/**
 * @brief Picks the gizmo colour of an audio source.
 * @param component Source component.
 * @param state Selection, missing resource and mute flags.
 * @return Error colour when missing, disabled colour when disabled or muted,
 * otherwise accent when selected or secondary.
 */
[[nodiscard]] ImU32 source_color(const ComponentRecord& component,
                                 const SourceState& state) {
    if (state.missing) {
        return palette().error;
    }
    if (!component.enabled || state.muted) {
        return palette().text_disabled;
    }
    return state.selected ? palette().accent : palette().text_secondary;
}

/**
 * @brief Draws one schema-driven row per property present on a component and
 * tracks edits.
 * @param context Editor state.
 * @param edit Entity edit receiving changes.
 * @param record Component whose values are edited.
 * @param type Schema listing the properties.
 * @param name Undo entry name.
 */
void generic_rows(EditorContext& context, EntityEdit& edit,
                  ComponentRecord& record, const ComponentTypeDescriptor& type,
                  const char* name) {
    for (const PropertyDescriptor& descriptor : type.properties) {
        PropertyValue* value = nullptr;
        for (PropertyEntry& entry : record.properties) {
            if (entry.key == descriptor.key) {
                value = &entry.value;
            }
        }
        if (value == nullptr) {
            continue;
        }
        if (property_value_row(context, descriptor, *value)) {
            edit.track(name, DocumentChange::Structure);
        }
    }
}

/** Inspector for audio source components, with preview controls. */
class AudioSourceInspector final : public InspectorContribution {
  public:
    /** @brief Returns the audio source component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_source;
    }

    /**
     * @brief Draws the source properties, the resolved asset path and preview,
     * stop and mute controls.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::audio_source);
        if (record == nullptr || type == nullptr ||
            !begin_property_table("audio_source")) {
            return;
        }
        generic_rows(context, edit, *record, *type, "Audio Source");
        const AssetReference resource = property_asset(*record, "resource");
        property_readonly("Asset", resource.last_known_path.empty()
                                       ? std::string{"none"}
                                       : resource.last_known_path);
        end_property_table();

        AudioPreview& preview = audio_preview();
        const bool has_resource = resource.asset.valid();
        ImGui::BeginDisabled(!has_resource);
        if (ImGui::Button("Preview")) {
            preview.play(context, resource);
        }
        ImGui::EndDisabled();
        ImGui::SameLine();
        ImGui::BeginDisabled(!preview.playing());
        if (ImGui::Button("Stop")) {
            preview.stop();
        }
        ImGui::EndDisabled();
        ImGui::SameLine();
        bool muted = preview.muted();
        if (ImGui::Checkbox("Mute preview", &muted)) {
            preview.set_muted(muted);
        }
    }
};

/** Inspector for audio listener components. */
class AudioListenerInspector final : public InspectorContribution {
  public:
    /** @brief Returns the audio listener component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_listener;
    }

    /**
     * @brief Draws the listener properties.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::audio_listener);
        if (record == nullptr || type == nullptr ||
            !begin_property_table("audio_listener")) {
            return;
        }
        generic_rows(context, edit, *record, *type, "Audio Listener");
        end_property_table();
    }
};

/** Inspector for audio zone components. */
class AudioZoneInspector final : public InspectorContribution {
  public:
    /** @brief Returns the audio zone component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_zone;
    }

    /**
     * @brief Draws the zone properties and its size in metres.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::audio_zone);
        if (record == nullptr || type == nullptr ||
            !begin_property_table("audio_zone")) {
            return;
        }
        generic_rows(context, edit, *record, *type, "Audio Zone");
        const Vec3 half =
            property_vec3(*record, "half_extents", Vec3{2.0F, 2.0F, 2.0F});
        property_readonly("Size", std::to_string(half.x * 2.0F) + " x " +
                                      std::to_string(half.y * 2.0F) + " x " +
                                      std::to_string(half.z * 2.0F) + " m");
        end_property_table();
    }
};

/** Viewport gizmo showing an audio source's position, facing, distance rings
 * and cone. */
class AudioSourceGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the audio source component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_source;
    }

    /**
     * @brief Draws the marker, direction, minimum and maximum distance rings
     * and cone angles; labels missing, disabled, muted and 2D sources.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Source component.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const AssetReference resource = property_asset(component, "resource");
        const bool missing =
            !resource.asset.valid() ||
            context.assets.index().path_for(resource.asset).empty();
        const bool muted = property_float(component, "gain", 1.0F) <= 0.0F;
        const ImU32 color =
            source_color(component, SourceState{selected, missing, muted});
        const GizmoStroke stroke{color, selected ? 1.5F : 1.0F};

        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);
        if (selected && (muted || missing || !component.enabled)) {
            draw.label(global.origin, color,
                       missing              ? "missing"
                       : !component.enabled ? "disabled"
                                            : "muted");
        }
        const Vec3 forward = -global.basis.z;
        draw.line(GizmoSegment{global.origin,
                               global.origin + (global.basis.x * 0.25F)},
                  stroke);
        draw.line(GizmoSegment{global.origin - (global.basis.x * 0.25F),
                               global.origin},
                  stroke);
        draw.line(
            GizmoSegment{global.origin, global.origin + (forward * 0.45F)},
            stroke);

        if (!property_bool(component, "spatial", true)) {
            if (selected) {
                draw.label(global.origin, color, "2D");
            }
            return;
        }
        const float minimum =
            property_float(component, "minimum_distance", 1.0F);
        const float maximum =
            property_float(component, "maximum_distance", 100.0F);
        for (const float radius : {minimum, maximum}) {
            const GizmoStroke ring{color,
                                   radius == minimum ? stroke.thickness : 1.0F};
            draw.circle(GizmoCircle{global.origin, world_up, radius}, ring);
            draw.circle(
                GizmoCircle{global.origin, Vec3{1.0F, 0.0F, 0.0F}, radius},
                ring);
            draw.circle(
                GizmoCircle{global.origin, Vec3{0.0F, 0.0F, 1.0F}, radius},
                ring);
        }
        const float outer =
            property_float(component, "cone_outer_degrees", 360.0F);
        if (outer < 360.0F) {
            const float inner =
                property_float(component, "cone_inner_degrees", 360.0F);
            draw.cone(GizmoCone{global.origin, forward, inner * 0.5F, minimum},
                      color);
            draw.cone(GizmoCone{global.origin, forward, outer * 0.5F, minimum},
                      palette().text_disabled);
        }
    }
};

/** Viewport gizmo showing an audio listener's position and orientation. */
class AudioListenerGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the audio listener component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_listener;
    }

    /**
     * @brief Draws the listener marker, ear ring, forward arrow and up line,
     * labelling an inactive listener when selected.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Listener component.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const ImU32 color =
            component.enabled
                ? (selected ? palette().accent : palette().text_secondary)
                : palette().text_disabled;
        const GizmoStroke stroke{color, selected ? 1.5F : 1.0F};
        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);
        draw.circle(GizmoCircle{global.origin, global.basis.x, 0.18F}, stroke);
        draw.arrow(GizmoSegment{global.origin,
                                global.origin - (global.basis.z * 0.6F)},
                   stroke);
        draw.line(GizmoSegment{global.origin,
                               global.origin + (global.basis.y * 0.35F)},
                  stroke);
        if (selected && !property_bool(component, "active", true)) {
            draw.label(global.origin, palette().warning, "inactive");
        }
    }
};

/** Viewport gizmo showing an audio zone's box, its transition margin and, when
 * selected, a floor fill. */
class AudioZoneGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the audio zone component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::audio_zone;
    }

    /**
     * @brief Draws the zone box, the outer transition box and, when selected, a
     * translucent floor.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Zone component.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const Vec3 half =
            property_vec3(component, "half_extents", Vec3{2.0F, 2.0F, 2.0F});
        const ImU32 color =
            component.enabled
                ? (selected ? palette().accent : palette().text_secondary)
                : palette().text_disabled;
        draw.box(global, Aabb{-half, half},
                 GizmoStroke{color, selected ? 1.5F : 1.0F});
        const float blend =
            property_float(component, "transition_distance", 1.0F);
        const Vec3 outer{half.x + blend, half.y + blend, half.z + blend};
        draw.box(global, Aabb{-outer, outer},
                 GizmoStroke{palette().text_disabled, 1.0F});
        if (!selected) {
            return;
        }
        const ImU32 fill = (color & 0x00FFFFFFu) | 0x22000000u;
        const std::array<Vec3, 4> corners{
            Vec3{-half.x, -half.y, -half.z}, Vec3{half.x, -half.y, -half.z},
            Vec3{half.x, -half.y, half.z}, Vec3{-half.x, -half.y, half.z}};
        std::array<ImVec2, 4> screen{};
        bool visible = true;
        for (std::size_t index = 0; index < corners.size(); ++index) {
            const std::optional<ImVec2> point =
                draw.project(global.origin + (global.basis * corners[index]));
            visible = visible && point.has_value();
            if (point.has_value()) {
                screen[index] = *point;
            }
        }
        if (visible) {
            draw.list()->AddConvexPolyFilled(
                screen.data(), static_cast<int>(screen.size()), fill);
        }
    }
};

/** Keeps the audio preview mixer in step with the editor frame, project and
 * open document. */
class AudioFrame final : public FrameContribution {
  public:
    /**
     * @brief Ducks the preview while the game runs and advances the mixer.
     * @param context Editor state.
     * @param frame Frame timing.
     */
    void update(EditorContext& context, const FrameInfo& frame) override {
        AudioPreview& preview = audio_preview();
        preview.set_ducked(context.launcher.running());
        preview.update(frame.delta_seconds);
    }

    /** @brief Releases the preview audio world when the project changes. */
    void project_changed() override {
        audio_preview().forget();
    }

    /** @brief Stops preview playback when a document closes. */
    void document_closed() override {
        audio_preview().stop();
    }
};

} // namespace

void register_audio_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<AudioSourceInspector>());
    registry.add_inspector(std::make_unique<AudioListenerInspector>());
    registry.add_inspector(std::make_unique<AudioZoneInspector>());
    registry.add_gizmo(std::make_unique<AudioSourceGizmo>());
    registry.add_gizmo(std::make_unique<AudioListenerGizmo>());
    registry.add_gizmo(std::make_unique<AudioZoneGizmo>());
    registry.add_panel(std::make_unique<AudioResourcePanel>());
    registry.add_frame(std::make_unique<AudioFrame>());
}

} // namespace voxel::editor
