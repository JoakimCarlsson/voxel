#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/document_edit.hpp"
#include "panels/panels.hpp"
#include "panels/property_table.hpp"

#include <array>
#include <cstddef>
#include <imgui.h>
#include <memory>
#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::editor {
namespace {

struct InspectorState {
    std::string message;
};

[[nodiscard]] InspectorState& state() {
    static InspectorState value;
    return value;
}

void draw_identity(EditorContext& context, Guid node) {
    EntityEdit edit{context, node};
    if (!edit.valid() || !begin_property_table("identity")) {
        return;
    }
    static_cast<void>(property_text("Name", edit.value().name));
    edit.track("Rename", DocumentChange::Node);
    static_cast<void>(property_checkbox("Active", edit.value().active));
    edit.track("Activate", DocumentChange::Node);
    property_readonly("Id", to_string(node));
    end_property_table();
}

void draw_transform(EditorContext& context, Guid node) {
    if (!ImGui::CollapsingHeader("Transform", ImGuiTreeNodeFlags_DefaultOpen)) {
        return;
    }
    EntityEdit edit{context, node};
    if (!edit.valid() || !begin_property_table("transform")) {
        return;
    }
    static_cast<void>(
        property_vector("Position", edit.value().transform.origin, 0.01F));
    edit.track("Move");

    Vec3 euler = euler_degrees_from_basis(edit.value().transform.basis);
    if (property_rotation("Rotation", euler)) {
        edit.value().transform.basis = basis_from_euler_degrees(euler);
    }
    edit.track("Rotate");
    end_property_table();
}

void draw_generic_component(EditorContext& context,
                            const ComponentTarget& target,
                            const ComponentTypeDescriptor& type) {
    EntityEdit edit{context, target.entity};
    if (!edit.valid()) {
        return;
    }
    ComponentRecord* record = edit.component(target.component);
    if (record == nullptr || !begin_property_table(type.key.c_str())) {
        return;
    }
    for (const PropertyDescriptor& descriptor : type.properties) {
        PropertyValue* value = nullptr;
        for (PropertyEntry& entry : record->properties) {
            if (entry.key == descriptor.key) {
                value = &entry.value;
            }
        }
        if (value != nullptr && value->type != descriptor.type) {
            property_readonly(descriptor.label.c_str(), "unavailable");
            continue;
        }
        if (value == nullptr) {
            PropertyValue fallback = descriptor.default_value;
            if (property_value_row(context, descriptor, fallback)) {
                record->set(descriptor.key, std::move(fallback));
            }
            edit.track(type.label.c_str(), DocumentChange::Structure);
            continue;
        }
        static_cast<void>(property_value_row(context, descriptor, *value));
        edit.track(type.label.c_str(), DocumentChange::Structure);
    }
    end_property_table();
}

void draw_unavailable_component(const ComponentRecord& component) {
    if (!begin_property_table(component.type.c_str())) {
        return;
    }
    property_readonly("Type", component.type);
    property_readonly("Schema", std::to_string(component.schema_version));
    property_readonly("Status", "no schema; the data is preserved");
    for (const PropertyEntry& entry : component.properties) {
        property_readonly(entry.key.c_str(),
                          property_type_key(entry.value.type));
    }
    end_property_table();
}

void remove_component(EditorContext& context, const ComponentTarget& target,
                      bool with_dependents) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const EntityRecord* record =
        find_entity(document->content(), target.entity);
    if (record == nullptr) {
        return;
    }
    const ComponentEdit edit = removed_component(
        *record, target.component, context.components, with_dependents);
    if (!edit.ok()) {
        state().message = edit.error;
        return;
    }
    state().message.clear();
    document->apply(std::make_unique<SetEntityCommand>(
        *record, edit.entity, "Remove Component", DocumentChange::Structure));
}

void add_component(EditorContext& context, Guid node,
                   const ComponentTypeDescriptor& type) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const EntityRecord* record = find_entity(document->content(), node);
    if (record == nullptr) {
        return;
    }
    const ComponentEdit edit =
        added_component(*record, type, context.components);
    if (!edit.ok()) {
        state().message = edit.error;
        return;
    }
    state().message.clear();
    document->apply(std::make_unique<SetEntityCommand>(
        *record, edit.entity, "Add Component", DocumentChange::Structure));
}

void draw_components(EditorContext& context, Guid node) {
    Document* document = context.document();
    const EntityRecord* record = find_entity(document->content(), node);
    if (record == nullptr) {
        return;
    }
    const std::vector<ComponentRecord> components = record->components;
    for (const ComponentRecord& component : components) {
        const ComponentTypeDescriptor* type =
            context.components.find(component.type);
        const std::string title =
            type == nullptr ? component.type + " (unavailable)" : type->label;
        ImGui::PushID(to_string(component.id).c_str());
        const bool open = ImGui::CollapsingHeader(
            title.c_str(),
            ImGuiTreeNodeFlags_DefaultOpen | ImGuiTreeNodeFlags_AllowOverlap);
        if (ImGui::BeginPopupContextItem("component_menu")) {
            if (ImGui::MenuItem("Remove Component")) {
                remove_component(context, ComponentTarget{node, component.id},
                                 false);
            }
            if (ImGui::MenuItem("Remove with Dependents")) {
                remove_component(context, ComponentTarget{node, component.id},
                                 true);
            }
            ImGui::EndPopup();
        }
        if (open) {
            if (type == nullptr) {
                draw_unavailable_component(component);
            } else if (InspectorContribution* contribution =
                           context.subsystems.inspector(component.type)) {
                contribution->inspect(context,
                                      ComponentTarget{node, component.id});
            } else {
                draw_generic_component(
                    context, ComponentTarget{node, component.id}, *type);
            }
        }
        ImGui::PopID();
    }

    if (ImGui::Button("Add Component", ImVec2{-FLT_MIN, 0.0F})) {
        ImGui::OpenPopup("add_component");
    }
    if (ImGui::BeginPopup("add_component")) {
        for (const ComponentTypeDescriptor& type : context.components.types()) {
            std::string reason;
            const bool allowed = can_add_component(*record, type, reason);
            if (ImGui::MenuItem(type.label.c_str(), nullptr, false, allowed)) {
                add_component(context, node, type);
            }
        }
        ImGui::EndPopup();
    }
    if (!state().message.empty()) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().warning));
        ImGui::TextWrapped("%s", state().message.c_str());
        ImGui::PopStyleColor();
    }
}

void set_override(EditorContext& context, Guid node,
                  const ComponentTarget& target, const std::string& property,
                  const PropertyValue& value) {
    Document* document = context.document();
    const PrefabInstanceRecord* record =
        document == nullptr ? nullptr
                            : find_instance(document->content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    for (PropertyOverride& existing : after.overrides) {
        if (existing.entity == target.entity &&
            existing.component == target.component &&
            existing.property == property) {
            existing.value = value;
            document->apply(std::make_unique<SetInstanceCommand>(
                *record, std::move(after), "Override",
                DocumentChange::Structure));
            return;
        }
    }
    after.overrides.push_back(
        PropertyOverride{target.entity, target.component, property, value});
    document->apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Override", DocumentChange::Structure));
}

void clear_override(EditorContext& context, Guid node,
                    const ComponentTarget& target,
                    const std::string& property) {
    Document* document = context.document();
    const PrefabInstanceRecord* record =
        document == nullptr ? nullptr
                            : find_instance(document->content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    std::erase_if(after.overrides, [&](const PropertyOverride& existing) {
        return existing.entity == target.entity &&
               existing.component == target.component &&
               existing.property == property;
    });
    if (after.overrides.size() == record->overrides.size()) {
        return;
    }
    document->apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Revert Override",
        DocumentChange::Structure));
}

[[nodiscard]] const PropertyOverride*
find_override(const PrefabInstanceRecord& instance,
              const ComponentTarget& target, const std::string& property) {
    for (const PropertyOverride& value : instance.overrides) {
        if (value.entity == target.entity &&
            value.component == target.component && value.property == property) {
            return &value;
        }
    }
    return nullptr;
}

void draw_orphaned_overrides(EditorContext& context, Guid node,
                             const PrefabInstanceRecord& instance,
                             const PrefabAsset& source) {
    const std::vector<OverrideDiagnostic> orphans =
        orphaned_overrides(instance, source.content, context.components);
    if (orphans.empty()) {
        return;
    }
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().warning));
    ImGui::TextWrapped("%zu override(s) no longer match the prefab",
                       orphans.size());
    ImGui::PopStyleColor();
    for (const OverrideDiagnostic& orphan : orphans) {
        ImGui::PushID(orphan.value.property.c_str());
        ImGui::TextUnformatted(
            (orphan.value.property + ": " + orphan.message).c_str());
        ImGui::SameLine();
        if (ImGui::SmallButton("Remove")) {
            clear_override(
                context, node,
                ComponentTarget{orphan.value.entity, orphan.value.component},
                orphan.value.property);
        }
        ImGui::PopID();
    }
}

void draw_overrides(EditorContext& context, Guid node) {
    Document* document = context.document();
    const PrefabInstanceRecord* instance =
        document == nullptr ? nullptr
                            : find_instance(document->content(), node);
    if (instance == nullptr) {
        return;
    }
    const PrefabAsset* source = nullptr;
    try {
        source = &context.assets.prefab(instance->prefab);
    } catch (const std::exception& failure) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().error));
        ImGui::TextWrapped("%s", failure.what());
        ImGui::PopStyleColor();
        return;
    }
    if (!ImGui::CollapsingHeader("Prefab Overrides",
                                 ImGuiTreeNodeFlags_DefaultOpen)) {
        return;
    }
    draw_orphaned_overrides(context, node, *instance, *source);

    for (const EntityRecord& entity : source->content.entities) {
        for (const ComponentRecord& component : entity.components) {
            const ComponentTypeDescriptor* type =
                context.components.find(component.type);
            if (type == nullptr) {
                continue;
            }
            const std::string title = entity.name + " / " + type->label;
            ImGui::PushID(to_string(component.id).c_str());
            if (ImGui::TreeNodeEx("##component",
                                  ImGuiTreeNodeFlags_SpanAvailWidth, "%s",
                                  title.c_str())) {
                if (begin_property_table("overrides")) {
                    for (const PropertyDescriptor& descriptor :
                         type->properties) {
                        const PropertyValue* authored =
                            component.find(descriptor.key);
                        if (authored == nullptr) {
                            continue;
                        }
                        const ComponentTarget target{entity.id, component.id};
                        const PropertyOverride* existing =
                            find_override(*instance, target, descriptor.key);
                        PropertyValue value =
                            existing == nullptr ? *authored : existing->value;
                        PropertyDescriptor shown = descriptor;
                        if (existing != nullptr) {
                            shown.label = "* " + shown.label;
                        }
                        ImGui::PushID(descriptor.key.c_str());
                        if (property_value_row(context, shown, value)) {
                            set_override(context, node, target, descriptor.key,
                                         value);
                        }
                        if (existing != nullptr &&
                            ImGui::BeginPopupContextItem("revert")) {
                            if (ImGui::MenuItem("Revert to prefab")) {
                                clear_override(context, node, target,
                                               descriptor.key);
                            }
                            ImGui::EndPopup();
                        }
                        ImGui::PopID();
                    }
                    end_property_table();
                }
                ImGui::TreePop();
            }
            ImGui::PopID();
        }
    }
}

void draw_instance(EditorContext& context, Guid node) {
    InstanceEdit edit{context, node};
    if (!edit.valid()) {
        return;
    }
    if (begin_property_table("instance")) {
        static_cast<void>(property_text("Name", edit.value().name));
        edit.track("Rename", DocumentChange::Node);
        static_cast<void>(property_checkbox("Active", edit.value().active));
        edit.track("Activate", DocumentChange::Node);
        property_readonly("Prefab", context.assets.index().path_for(
                                        edit.value().prefab.asset));
        property_readonly("Id", to_string(node));
        end_property_table();
    }
    if (ImGui::CollapsingHeader("Transform", ImGuiTreeNodeFlags_DefaultOpen)) {
        InstanceEdit placement{context, node};
        if (placement.valid() && begin_property_table("instance_transform")) {
            static_cast<void>(property_vector(
                "Position", placement.value().transform.origin, 0.01F));
            placement.track("Move");
            Vec3 euler =
                euler_degrees_from_basis(placement.value().transform.basis);
            if (property_rotation("Rotation", euler)) {
                placement.value().transform.basis =
                    basis_from_euler_degrees(euler);
            }
            placement.track("Rotate");
            end_property_table();
        }
    }
    draw_overrides(context, node);
}

[[nodiscard]] bool draw_environment(EnvironmentSettings& environment) {
    constexpr std::array<const char*, 2> background_modes{"color", "sky"};
    constexpr std::array<const char*, 2> ambient_sources{"color", "sky"};
    constexpr std::array<const char*, 2> tonemappers{"linear", "aces"};
    bool changed = false;

    int background_mode =
        environment.background_mode == BackgroundMode::Sky ? 1 : 0;
    if (property_combo("Background", background_mode, background_modes)) {
        environment.background_mode = background_mode == 1
                                          ? BackgroundMode::Sky
                                          : BackgroundMode::Color;
        changed = true;
    }
    if (environment.background_mode == BackgroundMode::Color) {
        changed |= property_color("Background color", environment.background);
    }

    int ambient_source =
        environment.ambient_source == AmbientSource::Sky ? 1 : 0;
    if (property_combo("Ambient", ambient_source, ambient_sources)) {
        environment.ambient_source =
            ambient_source == 1 ? AmbientSource::Sky : AmbientSource::Color;
        changed = true;
    }
    if (environment.ambient_source == AmbientSource::Color) {
        changed |= property_color("Ambient color", environment.ambient);
    }
    changed |= property_float("Ambient energy", environment.ambient_energy,
                              0.01F, 0.0F, 100.0F);

    if (environment.background_mode == BackgroundMode::Sky ||
        environment.ambient_source == AmbientSource::Sky) {
        changed |= property_color("Sky top", environment.sky_top);
        changed |= property_color("Sky horizon", environment.sky_horizon);
        changed |= property_color("Sky ground", environment.sky_ground);
        changed |= property_float("Sky energy", environment.sky_energy, 0.01F,
                                  0.0F, 100.0F);
    }

    changed |= property_checkbox("Occlusion", environment.ambient_occlusion);
    if (environment.ambient_occlusion) {
        changed |=
            property_float("Occlusion distance",
                           environment.ambient_occlusion_distance, 0.05F, 0.1F,
                           50.0F);
        changed |=
            property_float("Occlusion intensity",
                           environment.ambient_occlusion_intensity, 0.01F, 0.0F,
                           1.0F);
    }

    changed |= property_float("Exposure", environment.exposure, 0.01F, 0.001F,
                              100.0F);
    int tonemapper = environment.tonemapper == Tonemapper::Aces ? 1 : 0;
    if (property_combo("Tonemapper", tonemapper, tonemappers)) {
        environment.tonemapper =
            tonemapper == 1 ? Tonemapper::Aces : Tonemapper::Linear;
        changed = true;
    }
    return changed;
}

void draw_settings(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr || document->kind() != DocumentKind::Scene) {
        return;
    }
    if (!ImGui::CollapsingHeader("Scene Settings")) {
        return;
    }
    SceneSettings settings = document->settings();
    bool changed = false;
    if (begin_property_table("scene_settings")) {
        changed |= draw_environment(settings.environment);
        changed |=
            property_checkbox("Destruction", settings.destruction.enabled);
        changed |= property_float("Impact speed",
                                  settings.destruction.minimum_impact_speed,
                                  0.05F, 0.0F, 100.0F);

        std::vector<Guid> choices{Guid{}};
        std::vector<std::string> labels{"none"};
        for (const EntityRecord& entity : document->content().entities) {
            if (entity.find_component(component_keys::camera) != nullptr) {
                choices.push_back(entity.id);
                labels.push_back(entity.name);
            }
        }
        std::vector<const char*> items;
        items.reserve(labels.size());
        for (const std::string& label : labels) {
            items.push_back(label.c_str());
        }
        int current = 0;
        for (std::size_t index = 0; index < choices.size(); ++index) {
            if (choices[index] == settings.starting_camera) {
                current = static_cast<int>(index);
            }
        }
        if (property_combo("Start camera", current, items)) {
            settings.starting_camera =
                choices[static_cast<std::size_t>(current)];
            changed = true;
        }
        end_property_table();
    }
    if (changed) {
        document->apply(
            std::make_unique<SetSettingsCommand>(settings, "Scene Settings"));
    }
}

} // namespace

void draw_inspector_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No document open");
        return;
    }
    draw_settings(context);
    const Guid node = document->selection().primary();
    if (!has_node(document->content(), node)) {
        ImGui::TextDisabled("Nothing selected");
        return;
    }
    if (find_instance(document->content(), node) != nullptr) {
        draw_instance(context, node);
        return;
    }
    draw_identity(context, node);
    draw_transform(context, node);
    draw_components(context, node);
}

} // namespace voxel::editor
