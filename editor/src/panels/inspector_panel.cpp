#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/icons.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "panels/property_table.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <imgui.h>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::editor {
namespace {

constexpr const char* component_payload = "voxel.editor.component";

/** A component header command, deferred so it never edits the component list
 * that the header loop is walking. */
enum class ComponentCommand : std::uint8_t {
    None,
    Enable,
    Disable,
    Reset,
    Remove,
    RemoveWithDependents,
    MoveUp,
    MoveDown,
    Copy,
    Paste,
};

/** The panel's persistent state: the last message, copied component, pending
 * command and drag. */
struct InspectorState {
    std::string message;
    std::optional<ComponentRecord> clipboard;
    ComponentCommand command{ComponentCommand::None};
    ComponentTarget target{};
    Guid drag_from{};
    Guid drag_to{};
};

/** @brief Returns the panel's persistent state. */
[[nodiscard]] InspectorState& state() {
    static InspectorState value;
    return value;
}

/**
 * @brief Draws the name, active flag and identifier of an entity, tracking
 * edits as undo entries.
 * @param context Editor state.
 * @param node Entity inspected.
 */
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

/**
 * @brief Draws the position and rotation of an entity under a collapsible
 * header.
 * @param context Editor state.
 * @param node Entity inspected.
 */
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

/**
 * @brief Draws schema-driven rows for every property of a component, showing
 * mismatched types as unavailable and filling missing values from the defaults.
 * @param context Editor state.
 * @param target Entity and component drawn.
 * @param type Schema of the component.
 */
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

/**
 * @brief Draws the read-only type, schema version and property keys of a
 * component whose schema is not registered.
 * @param component Component shown.
 */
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

/**
 * @brief Removes a component as one undo entry, reporting a refusal in the
 * panel message.
 * @param context Editor state.
 * @param target Entity and component removed.
 * @param with_dependents True to remove the components that depend on it too.
 */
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

/**
 * @brief Adds a component and its prerequisites as one undo entry, reporting a
 * refusal in the panel message.
 * @param context Editor state.
 * @param node Entity receiving the component.
 * @param type Type added.
 */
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

/**
 * @brief Defers a component command until the header loop ends.
 * @param command Command to run.
 * @param target Entity and component it acts on.
 */
void request(ComponentCommand command, const ComponentTarget& target) {
    state().command = command;
    state().target = target;
}

/**
 * @brief Draws the component menu: reset, remove, reorder, copy and paste
 * values; each item requests a deferred command.
 * @param target Entity and component the menu acts on.
 * @param component Component record, whose type decides whether pasting is
 * possible.
 * @param type Schema, or null when unavailable.
 * @param first True when the component is first, disabling Move Up.
 * @param last True when the component is last, disabling Move Down.
 */
void draw_component_menu(const ComponentTarget& target,
                         const ComponentRecord& component,
                         const ComponentTypeDescriptor* type, bool first,
                         bool last) {
    const auto item = [&target](const char* glyph, const char* label,
                                ComponentCommand command, bool enabled) {
        const std::string shown =
            icons_available() ? std::string{glyph} + "  " + label : label;
        if (ImGui::MenuItem(shown.c_str(), nullptr, false, enabled)) {
            request(command, target);
        }
    };
    const bool known = type != nullptr;
    const bool removable = known && type->removable;
    item(VOXEL_ICON_RESET, "Reset", ComponentCommand::Reset, known);
    ImGui::Separator();
    item(VOXEL_ICON_TRASH, "Remove Component", ComponentCommand::Remove,
         removable);
    item(VOXEL_ICON_TRASH, "Remove with Dependents",
         ComponentCommand::RemoveWithDependents, removable);
    ImGui::Separator();
    item(VOXEL_ICON_UP, "Move Up", ComponentCommand::MoveUp, !first);
    item(VOXEL_ICON_DOWN, "Move Down", ComponentCommand::MoveDown, !last);
    ImGui::Separator();
    item(VOXEL_ICON_COPY, "Copy Component", ComponentCommand::Copy, true);
    const std::optional<ComponentRecord>& clipboard = state().clipboard;
    const bool pasteable =
        clipboard.has_value() && clipboard->type == component.type;
    item(VOXEL_ICON_PASTE, "Paste Component Values", ComponentCommand::Paste,
         pasteable);
}

/**
 * @brief Draws a component header with a foldout, enable box, type icon and
 * name and the type's own menu on the right; it is also a drag source and
 * target for reordering.
 * @param target Entity and component drawn.
 * @param component Component record.
 * @param type Schema, or null when unavailable.
 * @param first True when the component is first.
 * @param last True when the component is last.
 * @return True when the header is expanded.
 */
[[nodiscard]] bool draw_component_header(const ComponentTarget& target,
                                         const ComponentRecord& component,
                                         const ComponentTypeDescriptor* type,
                                         bool first, bool last) {
    const std::string title =
        type == nullptr ? component.type + " (unavailable)" : type->label;
    const bool open = ImGui::CollapsingHeader(
        "##header",
        ImGuiTreeNodeFlags_DefaultOpen | ImGuiTreeNodeFlags_AllowOverlap);
    ImGui::OpenPopupOnItemClick("component_menu",
                                ImGuiPopupFlags_MouseButtonRight);
    if (ImGui::BeginDragDropSource()) {
        const Guid moved = component.id;
        ImGui::SetDragDropPayload(component_payload, &moved, sizeof(moved));
        ImGui::TextUnformatted(title.c_str());
        ImGui::EndDragDropSource();
    }
    if (ImGui::BeginDragDropTarget()) {
        const ImGuiPayload* payload =
            ImGui::AcceptDragDropPayload(component_payload);
        if (payload != nullptr &&
            payload->DataSize == static_cast<int>(sizeof(Guid))) {
            Guid moved{};
            std::memcpy(&moved, payload->Data, sizeof(moved));
            state().drag_from = moved;
            state().drag_to = component.id;
        }
        ImGui::EndDragDropTarget();
    }

    ImGui::SameLine(ImGui::GetFrameHeight());
    bool enabled = component.enabled;
    if (ImGui::Checkbox("##enabled", &enabled)) {
        request(enabled ? ComponentCommand::Enable : ComponentCommand::Disable,
                target);
    }
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    if (icons_available()) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
        ImGui::TextUnformatted(component_glyph(type));
        ImGui::PopStyleColor();
        ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    }
    ImGui::PushStyleColor(
        ImGuiCol_Text,
        to_vec4(component.enabled ? palette().text : palette().text_disabled));
    ImGui::TextUnformatted(title.c_str());
    ImGui::PopStyleColor();

    const char* kebab = icons_available() ? VOXEL_ICON_KEBAB : "...";
    const float width = ImGui::CalcTextSize(kebab).x +
                        (ImGui::GetStyle().FramePadding.x * 2.0F);
    ImGui::SameLine(ImGui::GetWindowContentRegionMax().x - width);
    if (ImGui::SmallButton(kebab)) {
        ImGui::OpenPopup("component_menu");
    }
    if (ImGui::BeginPopup("component_menu")) {
        draw_component_menu(target, component, type, first, last);
        ImGui::EndPopup();
    }
    return open;
}

/**
 * @brief Runs and clears the deferred component command.
 * @param context Editor state.
 */
void run_component_command(EditorContext& context) {
    Document* document = context.document();
    const ComponentCommand command =
        std::exchange(state().command, ComponentCommand::None);
    const ComponentTarget target = state().target;
    if (document == nullptr || command == ComponentCommand::None) {
        return;
    }
    const EntityRecord* record =
        find_entity(document->content(), target.entity);
    const ComponentRecord* component =
        record == nullptr ? nullptr : record->find_component(target.component);
    if (component == nullptr) {
        return;
    }
    switch (command) {
    case ComponentCommand::None:
        break;
    case ComponentCommand::Enable:
    case ComponentCommand::Disable:
        set_component_enabled(*document, target,
                              command == ComponentCommand::Enable);
        break;
    case ComponentCommand::Reset:
        reset_component(*document, context.components, target);
        break;
    case ComponentCommand::Remove:
        remove_component(context, target, false);
        break;
    case ComponentCommand::RemoveWithDependents:
        remove_component(context, target, true);
        break;
    case ComponentCommand::MoveUp:
        move_component(*document, target, -1);
        break;
    case ComponentCommand::MoveDown:
        move_component(*document, target, 1);
        break;
    case ComponentCommand::Copy:
        state().clipboard = *component;
        state().message.clear();
        break;
    case ComponentCommand::Paste: {
        const std::optional<ComponentRecord>& clipboard = state().clipboard;
        std::string error;
        if (clipboard.has_value() &&
            !paste_component_values(*document, target, *clipboard, error)) {
            state().message = error;
        }
        break;
    }
    }
}

/**
 * @brief Applies and clears a completed header drag by moving the component to
 * the drop position.
 * @param context Editor state.
 */
void run_component_drag(EditorContext& context) {
    Document* document = context.document();
    const Guid from = std::exchange(state().drag_from, Guid{});
    const Guid onto = std::exchange(state().drag_to, Guid{});
    if (document == nullptr || !from.valid() || !onto.valid() || from == onto) {
        return;
    }
    const Guid node = document->selection().primary();
    const EntityRecord* record = find_entity(document->content(), node);
    if (record == nullptr) {
        return;
    }
    const auto index = [record](Guid id) {
        const auto found =
            std::ranges::find(record->components, id, &ComponentRecord::id);
        return found == record->components.end()
                   ? std::ptrdiff_t{0}
                   : found - record->components.begin();
    };
    move_component(*document, ComponentTarget{node, from},
                   index(onto) - index(from));
}

/**
 * @brief Draws every component of an entity with its inspector or generic rows,
 * then the Add Component menu and any message.
 * @param context Editor state.
 * @param node Entity inspected.
 */
void draw_components(EditorContext& context, Guid node) {
    Document* document = context.document();
    const EntityRecord* record = find_entity(document->content(), node);
    if (record == nullptr) {
        return;
    }
    const std::vector<ComponentRecord> components = record->components;
    for (std::size_t at = 0; at < components.size(); ++at) {
        const ComponentRecord& component = components[at];
        const ComponentTypeDescriptor* type =
            context.components.find(component.type);
        const ComponentTarget target{node, component.id};
        ImGui::PushID(to_string(component.id).c_str());
        const bool open = draw_component_header(
            target, component, type, at == 0, at + 1 == components.size());
        if (open) {
            if (type == nullptr) {
                draw_unavailable_component(component);
            } else if (InspectorContribution* contribution =
                           context.subsystems.inspector(component.type)) {
                contribution->inspect(context, target);
            } else {
                draw_generic_component(context, target, *type);
            }
        }
        ImGui::PopID();
    }
    run_component_command(context);
    run_component_drag(context);

    const std::string add = icons_available() ? VOXEL_ICON_PLUS
                                "  Add Component"
                                              : std::string{"Add Component"};
    if (ImGui::Button(add.c_str(), ImVec2{-FLT_MIN, 0.0F})) {
        ImGui::OpenPopup("add_component");
    }
    if (ImGui::BeginPopup("add_component")) {
        for (const ComponentTypeDescriptor& type : context.components.types()) {
            std::string reason;
            const bool allowed = can_add_component(*record, type, reason);
            const std::string label =
                icons_available()
                    ? std::string{component_glyph(&type)} + "  " + type.label
                    : type.label;
            if (ImGui::MenuItem(label.c_str(), nullptr, false, allowed)) {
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

/**
 * @brief Records a property override on a prefab instance.
 * @param context Editor state.
 * @param node Instance overridden.
 * @param target Entity and component inside the prefab.
 * @param property Property key.
 * @param value Overriding value.
 */
void set_override(EditorContext& context, Guid node,
                  const ComponentTarget& target, const std::string& property,
                  const PropertyValue& value) {
    if (Document* document = context.document(); document != nullptr) {
        set_instance_override(*document, node, target, property, value);
    }
}

/**
 * @brief Removes a property override from a prefab instance.
 * @param context Editor state.
 * @param node Instance modified.
 * @param target Entity and component inside the prefab.
 * @param property Property key.
 */
void clear_override(EditorContext& context, Guid node,
                    const ComponentTarget& target,
                    const std::string& property) {
    if (Document* document = context.document(); document != nullptr) {
        clear_instance_override(*document, node, target, property);
    }
}

/**
 * @brief Finds an override of a property on an instance.
 * @param instance Instance searched.
 * @param target Entity and component inside the prefab.
 * @param property Property key.
 * @return The override, or null when the property is not overridden.
 */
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

/**
 * @brief Lists overrides that no longer match the prefab, each with a Remove
 * button.
 * @param context Editor state.
 * @param node Instance inspected.
 * @param instance Instance record.
 * @param source Prefab the instance was made from.
 */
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

/**
 * @brief Draws the prefab's component properties of an instance with overridden
 * ones marked and revertable.
 * @param context Editor state.
 * @param node Instance inspected.
 */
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

/**
 * @brief Draws a prefab instance: name, active flag, prefab path, placement and
 * overrides.
 * @param context Editor state.
 * @param node Instance inspected.
 */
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

/**
 * @brief Draws the sky model and its parameters.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_sky_settings(EnvironmentSettings& environment) {
    constexpr std::array<const char*, 2> sky_models{"gradient", "physical"};
    bool changed = false;
    int sky_model = environment.sky_model == SkyModel::Physical ? 1 : 0;
    if (property_combo("Sky model", sky_model, sky_models)) {
        environment.sky_model =
            sky_model == 1 ? SkyModel::Physical : SkyModel::Gradient;
        changed = true;
    }
    if (environment.sky_model == SkyModel::Physical) {
        changed |=
            property_float("Haze", environment.sky_haze, 0.01F, 0.0F, 10.0F);
        changed |= property_color("Ground albedo", environment.sky_ground);
    } else {
        changed |= property_color("Sky top", environment.sky_top);
        changed |= property_color("Sky horizon", environment.sky_horizon);
        changed |= property_color("Sky ground", environment.sky_ground);
    }
    changed |= property_float("Sky energy", environment.sky_energy, 0.01F, 0.0F,
                              100.0F);
    changed |= property_float("Star energy", environment.star_energy, 0.01F,
                              0.0F, 100.0F);
    changed |= property_vector("Star axis", environment.star_axis, 0.01F);
    changed |= property_float("Star rotation", environment.star_rotation, 0.5F,
                              -360.0F, 360.0F, "%.1f deg");
    return changed;
}

/**
 * @brief Draws the background mode and colour, plus the sky settings when the
 * sky is used.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_background_settings(EnvironmentSettings& environment) {
    constexpr std::array<const char*, 2> background_modes{"color", "sky"};
    bool changed = false;
    int background_mode =
        environment.background_mode == BackgroundMode::Sky ? 1 : 0;
    if (property_combo("Mode", background_mode, background_modes)) {
        environment.background_mode =
            background_mode == 1 ? BackgroundMode::Sky : BackgroundMode::Color;
        changed = true;
    }
    if (environment.background_mode == BackgroundMode::Color) {
        changed |= property_color("Colour", environment.background);
    }
    if (environment.background_mode == BackgroundMode::Sky ||
        environment.ambient_source == AmbientSource::Sky) {
        changed |= draw_sky_settings(environment);
    }
    return changed;
}

/**
 * @brief Draws the ambient light source, colour and energy.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_ambient_settings(EnvironmentSettings& environment) {
    constexpr std::array<const char*, 2> ambient_sources{"color", "sky"};
    bool changed = false;
    int ambient_source =
        environment.ambient_source == AmbientSource::Sky ? 1 : 0;
    if (property_combo("Source", ambient_source, ambient_sources)) {
        environment.ambient_source =
            ambient_source == 1 ? AmbientSource::Sky : AmbientSource::Color;
        changed = true;
    }
    if (environment.ambient_source == AmbientSource::Color) {
        changed |= property_color("Colour", environment.ambient);
    }
    changed |= property_float("Energy", environment.ambient_energy, 0.01F, 0.0F,
                              100.0F);
    return changed;
}

/**
 * @brief Draws the ambient occlusion switch and its parameters.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_occlusion_settings(EnvironmentSettings& environment) {
    bool changed = property_checkbox("Enabled", environment.ambient_occlusion);
    if (environment.ambient_occlusion) {
        changed |=
            property_float("Distance", environment.ambient_occlusion_distance,
                           0.05F, 0.1F, 50.0F);
        changed |=
            property_float("Intensity", environment.ambient_occlusion_intensity,
                           0.01F, 0.0F, 1.0F);
    }
    return changed;
}

/**
 * @brief Draws the soft shadow switch and softness.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_shadow_settings(EnvironmentSettings& environment) {
    bool changed =
        property_checkbox("Soft shadows", environment.soft_shadows_enabled);
    if (environment.soft_shadows_enabled) {
        changed |= property_float("Softness", environment.shadow_softness,
                                  0.01F, 0.0F, 4.0F);
    }
    return changed;
}

/**
 * @brief Draws the temporal anti-aliasing switch and history weight.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_taa_settings(EnvironmentSettings& environment) {
    bool changed = property_checkbox("Enabled", environment.taa_enabled);
    if (environment.taa_enabled) {
        changed |=
            property_float("History weight", environment.taa_history_weight,
                           0.01F, 0.0F, 0.95F, "%.2f");
    }
    return changed;
}

/**
 * @brief Draws the bloom switch, threshold and intensity.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_bloom_settings(EnvironmentSettings& environment) {
    bool changed = property_checkbox("Enabled", environment.bloom_enabled);
    if (environment.bloom_enabled) {
        changed |= property_float("Threshold", environment.bloom_threshold,
                                  0.05F, 0.0F, 100.0F);
        changed |= property_float("Intensity", environment.bloom_intensity,
                                  0.005F, 0.0F, 1.0F, "%.3f");
    }
    return changed;
}

/**
 * @brief Draws the exposure mode and parameters and the tone mapper.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_exposure_settings(EnvironmentSettings& environment) {
    constexpr std::array<const char*, 2> tonemappers{"linear", "aces"};
    constexpr std::array<const char*, 2> exposure_modes{"manual", "auto"};
    bool changed = false;
    int exposure_mode = environment.exposure_mode == ExposureMode::Auto ? 1 : 0;
    if (property_combo("Mode", exposure_mode, exposure_modes)) {
        environment.exposure_mode =
            exposure_mode == 1 ? ExposureMode::Auto : ExposureMode::Manual;
        changed = true;
    }
    const bool automatic = environment.exposure_mode == ExposureMode::Auto;
    changed |= property_float(automatic ? "Compensation" : "Exposure",
                              environment.exposure, 0.01F, 0.001F, 100.0F);
    if (automatic) {
        AutoExposure& adaptation = environment.auto_exposure;
        changed |= property_float("Minimum", adaptation.minimum, 0.01F, 0.001F,
                                  100.0F);
        changed |= property_float("Maximum", adaptation.maximum, 0.01F, 0.001F,
                                  1000.0F);
        changed |= property_float("Speed", adaptation.speed, 0.01F, 0.0F, 20.0F,
                                  "%.2f /s");
        changed |= property_float("Key", adaptation.key, 0.005F, 0.001F, 1.0F);
    }
    int tonemapper = environment.tonemapper == Tonemapper::Aces ? 1 : 0;
    if (property_combo("Tone mapper", tonemapper, tonemappers)) {
        environment.tonemapper =
            tonemapper == 1 ? Tonemapper::Aces : Tonemapper::Linear;
        changed = true;
    }
    return changed;
}

/**
 * @brief Draws the fog switch and parameters.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_fog_settings(EnvironmentSettings& environment) {
    Fog& fog = environment.fog;
    bool changed = property_checkbox("Enabled", fog.enabled);
    if (fog.enabled) {
        changed |= property_color("Colour", fog.color);
        changed |=
            property_float("Density", fog.density, 0.001F, 0.0F, 2.0F, "%.4f");
        changed |= property_float("Height", fog.height, 0.05F, -1000.0F,
                                  1000.0F, "%.2f m");
        changed |= property_float("Falloff", fog.falloff, 0.005F, 0.0F, 10.0F);
        changed |= property_float("Forward scattering", fog.anisotropy, 0.01F,
                                  -0.95F, 0.95F);
        changed |= property_float("Distance", fog.distance, 0.5F, 1.0F, 500.0F,
                                  "%.1f m");
        changed |= property_float("Ambient", fog.ambient, 0.01F, 0.0F, 10.0F);
    }
    return changed;
}

/**
 * @brief Draws the cloud switch and parameters.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_cloud_settings(EnvironmentSettings& environment) {
    Clouds& clouds = environment.clouds;
    bool changed = property_checkbox("Enabled", clouds.enabled);
    if (clouds.enabled) {
        changed |=
            property_float("Coverage", clouds.coverage, 0.005F, 0.0F, 1.0F);
        changed |=
            property_float("Density", clouds.density, 0.01F, 0.0F, 10.0F);
        changed |= property_float("Type", clouds.type, 0.005F, 0.0F, 1.0F);
        changed |= property_float("Bottom", clouds.bottom, 10.0F, 0.0F,
                                  20000.0F, "%.0f m");
        changed |= property_float("Thickness", clouds.thickness, 10.0F, 100.0F,
                                  10000.0F, "%.0f m");
        changed |=
            property_float("Erosion", clouds.erosion, 0.005F, 0.0F, 1.0F);
        changed |= property_vector("Wind", clouds.wind, 0.1F);
        changed |= property_float("Shadow", clouds.shadow, 0.005F, 0.0F, 1.0F);
        changed |= property_float("Shadow extent", clouds.shadow_extent, 10.0F,
                                  10.0F, 100000.0F, "%.0f m");
        changed |= property_float("Shape scale", clouds.shape_scale, 10.0F,
                                  10.0F, 100000.0F, "%.0f m");
        changed |= property_float("Detail scale", clouds.detail_scale, 10.0F,
                                  10.0F, 100000.0F, "%.0f m");
        changed |= property_float("Weather scale", clouds.weather_scale, 50.0F,
                                  10.0F, 500000.0F, "%.0f m");
        changed |= property_float("Extinction", clouds.extinction, 0.001F, 0.0F,
                                  1.0F, "%.3f /m");
        changed |=
            property_float("Forward scattering", clouds.forward_scattering,
                           0.01F, -0.95F, 0.95F);
        changed |= property_float("Back scattering", clouds.back_scattering,
                                  0.01F, -0.95F, 0.95F);
        changed |= property_float("Back weight", clouds.back_weight, 0.01F,
                                  0.0F, 1.0F);
        changed |=
            property_float("Sun scale", clouds.sun_scale, 0.01F, 0.0F, 20.0F);
        changed |= property_float("Ambient scale", clouds.ambient_scale, 0.01F,
                                  0.0F, 20.0F);
        changed |= property_float("Ambient dimming", clouds.ambient_dimming,
                                  0.01F, 0.0F, 1.0F);
    }
    return changed;
}

/**
 * @brief Draws the physical atmosphere parameters.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_atmosphere_settings(EnvironmentSettings& environment) {
    Atmosphere& atmosphere = environment.atmosphere;
    bool changed = property_float("Planet radius", atmosphere.planet_radius,
                                  1000.0F, 1000.0F, 1e8F, "%.0f m");
    changed |= property_float("Height", atmosphere.height, 100.0F, 100.0F, 1e6F,
                              "%.0f m");
    Vec3 rayleigh{atmosphere.rayleigh.r, atmosphere.rayleigh.g,
                  atmosphere.rayleigh.b};
    if (property_vector("Rayleigh", rayleigh, 0.01F)) {
        atmosphere.rayleigh = Color{rayleigh.x, rayleigh.y, rayleigh.z};
        changed = true;
    }
    changed |= property_float("Rayleigh height", atmosphere.rayleigh_height,
                              10.0F, 1.0F, 1e6F, "%.0f m");
    changed |= property_float("Mie height", atmosphere.mie_height, 10.0F, 1.0F,
                              1e6F, "%.0f m");
    changed |= property_float("Mie anisotropy", atmosphere.mie_anisotropy,
                              0.01F, -0.95F, 0.95F);
    changed |= property_float("Ozone", atmosphere.ozone, 0.01F, 0.0F, 20.0F);
    return changed;
}

/**
 * @brief Draws a collapsible group of environment settings in its own property
 * table.
 * @param label Group title.
 * @param environment Edited settings.
 * @param draw_properties Draws the group's rows and reports whether a value
 * changed.
 * @return True when a value changed.
 */
[[nodiscard]] bool
draw_graphics_section(const char* label, EnvironmentSettings& environment,
                      bool (*draw_properties)(EnvironmentSettings&)) {
    if (!ImGui::TreeNodeEx(label, ImGuiTreeNodeFlags_DefaultOpen)) {
        return false;
    }
    bool changed = false;
    if (begin_property_table("properties")) {
        changed = draw_properties(environment);
        end_property_table();
    }
    ImGui::TreePop();
    return changed;
}

/**
 * @brief Draws the graphics settings groups; the atmosphere group appears only
 * with the physical sky.
 * @param environment Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_environment(EnvironmentSettings& environment) {
    if (!ImGui::TreeNodeEx("Graphics Settings",
                           ImGuiTreeNodeFlags_DefaultOpen)) {
        return false;
    }
    bool changed = false;
    changed |=
        draw_graphics_section("Shadows", environment, draw_shadow_settings);
    changed |= draw_graphics_section("TAA", environment, draw_taa_settings);
    changed |= draw_graphics_section("Bloom", environment, draw_bloom_settings);
    changed |= draw_graphics_section("Fog", environment, draw_fog_settings);
    changed |=
        draw_graphics_section("Clouds", environment, draw_cloud_settings);
    if (environment.sky_model == SkyModel::Physical) {
        changed |= draw_graphics_section("Atmosphere", environment,
                                         draw_atmosphere_settings);
    }
    changed |= draw_graphics_section("Background & Sky", environment,
                                     draw_background_settings);
    changed |= draw_graphics_section("Ambient Light", environment,
                                     draw_ambient_settings);
    changed |= draw_graphics_section("Ambient Occlusion", environment,
                                     draw_occlusion_settings);
    changed |= draw_graphics_section("Exposure & Tone Mapping", environment,
                                     draw_exposure_settings);
    ImGui::TreePop();
    return changed;
}

/**
 * @brief Draws a collapsible group of physics settings in its own property
 * table.
 * @param label Group title.
 * @param physics Edited settings.
 * @param draw_properties Draws the group's rows and reports whether a value
 * changed.
 * @return True when a value changed.
 */
[[nodiscard]] bool
draw_physics_section(const char* label, PhysicsSettings& physics,
                     bool (*draw_properties)(PhysicsSettings&)) {
    if (!ImGui::TreeNodeEx(label, ImGuiTreeNodeFlags_DefaultOpen)) {
        return false;
    }
    bool changed = false;
    if (begin_property_table("properties")) {
        changed = draw_properties(physics);
        end_property_table();
    }
    ImGui::TreePop();
    return changed;
}

/**
 * @brief Draws gravity, step, substep and continuous collision settings.
 * @param physics Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_simulation_settings(PhysicsSettings& physics) {
    bool changed = false;
    changed |= property_vector("Gravity", physics.gravity, 0.05F);
    changed |= property_float("Fixed step", physics.fixed_step_seconds, 0.0001F,
                              0.001F, 0.1F, "%.4f s");
    changed |= property_count("Substeps", physics.substeps, 1, 32);
    changed |= property_count("Max steps per frame",
                              physics.max_steps_per_frame, 1, 16);
    changed |=
        property_checkbox("Continuous collision", physics.continuous_enabled);
    return changed;
}

/**
 * @brief Draws contact solver settings.
 * @param physics Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_contact_settings(PhysicsSettings& physics) {
    bool changed = false;
    changed |= property_float("Contact hertz", physics.contact_hertz, 0.5F,
                              1.0F, 240.0F, "%.1f Hz");
    changed |= property_float("Damping ratio", physics.contact_damping_ratio,
                              0.1F, 0.0F, 100.0F);
    changed |= property_float("Push-out speed", physics.contact_push_out_speed,
                              0.05F, 0.0F, 100.0F, "%.2f m/s");
    changed |=
        property_float("Restitution threshold", physics.restitution_threshold,
                       0.05F, 0.0F, 100.0F, "%.2f m/s");
    changed |= property_float("Linear slop", physics.linear_slop, 0.0005F, 0.0F,
                              0.1F, "%.4f m");
    return changed;
}

/**
 * @brief Draws sleeping switch, thresholds and delay.
 * @param physics Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_sleeping_settings(PhysicsSettings& physics) {
    bool changed = false;
    changed |= property_checkbox("Sleeping", physics.sleeping_enabled);
    changed |=
        property_float("Linear threshold", physics.sleep_velocity_threshold,
                       0.005F, 0.0F, 10.0F, "%.3f m/s");
    changed |= property_float("Angular threshold",
                              physics.sleep_angular_velocity_threshold, 0.005F,
                              0.0F, 10.0F, "%.3f rad/s");
    changed |= property_float("Time to sleep", physics.time_to_sleep, 0.05F,
                              0.0F, 60.0F, "%.2f s");
    return changed;
}

/**
 * @brief Draws the physics settings groups.
 * @param physics Edited settings.
 * @return True when a value changed.
 */
[[nodiscard]] bool draw_physics(PhysicsSettings& physics) {
    if (!ImGui::TreeNodeEx("Physics Settings",
                           ImGuiTreeNodeFlags_DefaultOpen)) {
        return false;
    }
    bool changed = false;
    changed |=
        draw_physics_section("Simulation", physics, draw_simulation_settings);
    changed |= draw_physics_section("Contacts", physics, draw_contact_settings);
    changed |=
        draw_physics_section("Sleeping", physics, draw_sleeping_settings);
    ImGui::TreePop();
    return changed;
}

/**
 * @brief Draws the scene settings of an open scene document and applies a
 * change as one undo entry.
 * @param context Editor state.
 */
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
    changed |= draw_environment(settings.environment);
    changed |= draw_physics(settings.physics);
    if (ImGui::TreeNodeEx("General Settings", ImGuiTreeNodeFlags_DefaultOpen)) {
        if (begin_property_table("scene_settings")) {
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
        ImGui::TreePop();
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
