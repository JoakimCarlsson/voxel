#include "panels/property_table.hpp"

#include "app/authoring.hpp"
#include "app/theme.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>

namespace voxel::editor {
namespace {

constexpr float label_column_ratio = 0.38F;
constexpr std::size_t text_capacity = 256;
constexpr const char* asset_payload = "voxel.editor.asset";

/** @brief Returns the theme colours of the X, Y and Z axes. */
constexpr std::array<ImU32, 3> axis_colors() noexcept {
    return {palette().axis_x, palette().axis_y, palette().axis_z};
}

/**
 * @brief Draws one drag field outlined in the colour of its axis.
 * @param id ImGui item identifier.
 * @param axis Axis index, 0 to 2.
 * @param value Edited component.
 * @param speed Change per dragged pixel.
 * @param format printf format used to display the value.
 * @return True when the value changed.
 */
bool drag_axis(const char* id, int axis, float& value, float speed,
               const char* format) {
    ImGui::PushStyleColor(
        ImGuiCol_Border,
        to_vec4(axis_colors()[static_cast<std::size_t>(axis)]));
    const bool changed =
        ImGui::DragFloat(id, &value, speed, 0.0F, 0.0F, format);
    ImGui::PopStyleColor();
    return changed;
}

/**
 * @brief Builds the text shown for an asset reference.
 * @param context Editor state providing the asset index.
 * @param reference Reference to describe.
 * @return The project path, "none" for an invalid reference, or "missing"
 * followed by the last known path or identifier.
 */
[[nodiscard]] std::string reference_label(EditorContext& context,
                                          const AssetReference& reference) {
    if (!reference.asset.valid()) {
        return "none";
    }
    std::string path = context.assets.index().path_for(reference.asset);
    if (!path.empty()) {
        return path;
    }
    return reference.last_known_path.empty()
               ? "missing " + to_string(reference.asset)
               : "missing " + reference.last_known_path;
}

/**
 * @brief Draws an asset reference row that accepts dropped assets from the
 * project panel.
 * @param context Editor state providing the asset index.
 * @param descriptor Schema entry for the property.
 * @param value Edited value whose asset reference is replaced on drop.
 * @return True when an asset was dropped.
 */
bool asset_row(EditorContext& context, const PropertyDescriptor& descriptor,
               PropertyValue& value) {
    property_label(descriptor.label.c_str());
    const std::string text = reference_label(context, value.asset);
    ImGui::PushID(descriptor.key.c_str());
    ImGui::Button(text.c_str(), ImVec2{-FLT_MIN, 0.0F});
    ImGui::PopID();
    bool changed = false;
    if (ImGui::BeginDragDropTarget()) {
        const ImGuiPayload* payload =
            ImGui::AcceptDragDropPayload(asset_payload);
        if (payload != nullptr && payload->Data != nullptr) {
            const std::string relative{static_cast<const char*>(payload->Data)};
            const Guid id = context.assets.index().id_for(relative);
            if (id.valid()) {
                value.asset = AssetReference{id, relative};
                changed = true;
            }
        }
        ImGui::EndDragDropTarget();
    }
    return changed;
}

/**
 * @brief Draws a combo box choosing an entity of the open document, or none.
 * @param context Editor state providing the document.
 * @param descriptor Schema entry for the property.
 * @param value Edited value whose entity reference is replaced on selection.
 * @return True when the selection changed; false also when no document is open.
 */
bool entity_row(EditorContext& context, const PropertyDescriptor& descriptor,
                PropertyValue& value) {
    const Document* document = context.document();
    if (document == nullptr) {
        return false;
    }
    property_label(descriptor.label.c_str());
    std::vector<Guid> choices{Guid{}};
    std::vector<std::string> labels{"none"};
    for (const NodeRef& node : node_order(document->content())) {
        choices.push_back(node.id);
        labels.emplace_back(node_name(document->content(), node.id));
    }
    int current = 0;
    for (std::size_t index = 0; index < choices.size(); ++index) {
        if (choices[index] == value.entity.entity) {
            current = static_cast<int>(index);
        }
    }
    std::vector<const char*> items;
    items.reserve(labels.size());
    for (const std::string& label : labels) {
        items.push_back(label.c_str());
    }
    ImGui::PushID(descriptor.key.c_str());
    const bool changed = ImGui::Combo("##value", &current, items.data(),
                                      static_cast<int>(items.size()));
    ImGui::PopID();
    if (changed) {
        value.entity.instances.clear();
        value.entity.entity = choices[static_cast<std::size_t>(current)];
    }
    return changed;
}

/**
 * @brief Draws a combo box over the options of an enumerated property.
 * @param descriptor Schema entry listing the options.
 * @param value Edited value whose text holds the selected option key.
 * @return True when the selection changed; false also when there are no
 * options.
 */
bool enum_row(const PropertyDescriptor& descriptor, PropertyValue& value) {
    property_label(descriptor.label.c_str());
    std::vector<const char*> items;
    items.reserve(descriptor.options.size());
    int current = 0;
    for (std::size_t index = 0; index < descriptor.options.size(); ++index) {
        items.push_back(descriptor.options[index].label.c_str());
        if (descriptor.options[index].key == value.text) {
            current = static_cast<int>(index);
        }
    }
    if (items.empty()) {
        return false;
    }
    ImGui::PushID(descriptor.key.c_str());
    const bool changed = ImGui::Combo("##value", &current, items.data(),
                                      static_cast<int>(items.size()));
    ImGui::PopID();
    if (changed) {
        value.text = descriptor.options[static_cast<std::size_t>(current)].key;
    }
    return changed;
}

} // namespace

void EditTracker::begin(EditKey key, const EntityRecord& before) {
    key_ = key;
    entity_before_ = before;
    active_ = true;
}

void EditTracker::begin(EditKey key, const PrefabInstanceRecord& before) {
    key_ = key;
    instance_before_ = before;
    active_ = true;
}

bool EditTracker::active(EditKey key) const noexcept {
    return active_ && key_ == key;
}

const EntityRecord& EditTracker::entity_before() const noexcept {
    return entity_before_;
}

const PrefabInstanceRecord& EditTracker::instance_before() const noexcept {
    return instance_before_;
}

void EditTracker::clear() noexcept {
    active_ = false;
    key_ = EditKey{};
}

bool begin_property_table(const char* id) {
    if (!ImGui::BeginTable(id, 2,
                           ImGuiTableFlags_SizingStretchProp |
                               ImGuiTableFlags_PadOuterX)) {
        return false;
    }
    ImGui::TableSetupColumn("label", ImGuiTableColumnFlags_WidthStretch,
                            label_column_ratio);
    ImGui::TableSetupColumn("value", ImGuiTableColumnFlags_WidthStretch,
                            1.0F - label_column_ratio);
    return true;
}

void end_property_table() {
    ImGui::EndTable();
}

void property_label(const char* label) {
    ImGui::TableNextRow();
    ImGui::TableSetColumnIndex(0);
    ImGui::AlignTextToFramePadding();
    ImGui::TextUnformatted(label);
    ImGui::TableSetColumnIndex(1);
    ImGui::SetNextItemWidth(-FLT_MIN);
}

bool property_text(const char* label, std::string& value) {
    property_label(label);
    std::array<char, text_capacity> buffer{};
    const std::size_t copied = std::min(value.size(), buffer.size() - 1);
    std::ranges::copy_n(value.begin(), static_cast<std::ptrdiff_t>(copied),
                        buffer.begin());
    ImGui::PushID(label);
    const bool changed =
        ImGui::InputText("##value", buffer.data(), buffer.size());
    ImGui::PopID();
    if (changed) {
        value = buffer.data();
    }
    return changed;
}

bool property_float(const char* label, float& value, float speed, float low,
                    float high, const char* format) {
    property_label(label);
    ImGui::PushID(label);
    const bool changed =
        ImGui::DragFloat("##value", &value, speed, low, high, format);
    ImGui::PopID();
    return changed;
}

bool property_count(const char* label, std::uint32_t& value, std::uint32_t low,
                    std::uint32_t high) {
    property_label(label);
    ImGui::PushID(label);
    auto shown = static_cast<int>(value);
    const bool changed = ImGui::DragInt(
        "##value", &shown, 0.1F, static_cast<int>(low), static_cast<int>(high));
    if (changed) {
        value = static_cast<std::uint32_t>(shown);
    }
    ImGui::PopID();
    return changed;
}

bool property_vector(const char* label, Vec3& value, float speed) {
    property_label(label);
    ImGui::PushID(label);
    const float width = (ImGui::GetContentRegionAvail().x -
                         (ImGui::GetStyle().ItemInnerSpacing.x * 2.0F)) /
                        3.0F;
    bool changed = false;
    ImGui::SetNextItemWidth(width);
    changed |= drag_axis("##x", 0, value.x, speed, "%.3f");
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    ImGui::SetNextItemWidth(width);
    changed |= drag_axis("##y", 1, value.y, speed, "%.3f");
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    ImGui::SetNextItemWidth(-FLT_MIN);
    changed |= drag_axis("##z", 2, value.z, speed, "%.3f");
    ImGui::PopID();
    return changed;
}

bool property_rotation(const char* label, Vec3& euler_degrees) {
    return property_vector(label, euler_degrees, 0.5F);
}

bool property_color(const char* label, Color& value) {
    property_label(label);
    std::array<float, 3> components{value.r, value.g, value.b};
    ImGui::PushID(label);
    const bool changed = ImGui::ColorEdit3("##value", components.data(),
                                           ImGuiColorEditFlags_NoInputs |
                                               ImGuiColorEditFlags_Float);
    ImGui::PopID();
    if (changed) {
        value = Color{components[0], components[1], components[2]};
    }
    return changed;
}

bool property_checkbox(const char* label, bool& value) {
    property_label(label);
    ImGui::PushID(label);
    const bool changed = ImGui::Checkbox("##value", &value);
    ImGui::PopID();
    return changed;
}

bool property_combo(const char* label, int& value,
                    std::span<const char* const> items) {
    property_label(label);
    ImGui::PushID(label);
    const bool changed = ImGui::Combo("##value", &value, items.data(),
                                      static_cast<int>(items.size()));
    ImGui::PopID();
    return changed;
}

bool property_path(const char* label, std::string& value, const char* hint) {
    property_label(label);
    std::array<char, text_capacity> buffer{};
    const std::size_t copied = std::min(value.size(), buffer.size() - 1);
    std::ranges::copy_n(value.begin(), static_cast<std::ptrdiff_t>(copied),
                        buffer.begin());
    ImGui::PushID(label);
    const bool changed = ImGui::InputTextWithHint(
        "##value", hint == nullptr ? "" : hint, buffer.data(), buffer.size());
    ImGui::PopID();
    if (changed) {
        value = buffer.data();
    }
    return changed;
}

void property_readonly(const char* label, std::string_view value) {
    property_label(label);
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
    ImGui::AlignTextToFramePadding();
    ImGui::TextUnformatted(value.data(), value.data() + value.size());
    ImGui::PopStyleColor();
}

bool property_value_row(EditorContext& context,
                        const PropertyDescriptor& descriptor,
                        PropertyValue& value) {
    const char* label = descriptor.label.empty() ? descriptor.key.c_str()
                                                 : descriptor.label.c_str();
    switch (value.type) {
    case PropertyType::Bool:
        return property_checkbox(label, value.boolean);
    case PropertyType::Int: {
        property_label(label);
        int number = static_cast<int>(value.integer);
        ImGui::PushID(descriptor.key.c_str());
        const bool changed =
            ImGui::DragInt("##value", &number, std::max(descriptor.step, 1.0F),
                           static_cast<int>(descriptor.minimum),
                           static_cast<int>(descriptor.maximum));
        ImGui::PopID();
        if (changed) {
            value.integer = number;
        }
        return changed;
    }
    case PropertyType::Float:
        return property_float(label, value.number,
                              descriptor.step <= 0.0F ? 0.01F : descriptor.step,
                              descriptor.minimum, descriptor.maximum);
    case PropertyType::String:
        return property_text(label, value.text);
    case PropertyType::Enum:
        return enum_row(descriptor, value);
    case PropertyType::Vec3:
        return property_vector(label, value.vector, 0.01F);
    case PropertyType::Color:
        return property_color(label, value.color);
    case PropertyType::Rotation: {
        Vec3 euler = euler_degrees_from_basis(basis_from_quat(value.rotation));
        if (property_rotation(label, euler)) {
            value.rotation = quat_from_basis(basis_from_euler_degrees(euler));
            return true;
        }
        return false;
    }
    case PropertyType::Transform:
        return property_vector(label, value.transform.origin, 0.01F);
    case PropertyType::AssetRef:
        return asset_row(context, descriptor, value);
    case PropertyType::EntityRef:
    case PropertyType::ComponentRef:
        return entity_row(context, descriptor, value);
    case PropertyType::Array:
        break;
    }
    property_readonly(label, std::to_string(value.items.size()) + " item(s)");
    return false;
}

EntityEdit::EntityEdit(EditorContext& context, Guid entity)
    : context_{&context}, entity_{entity} {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const EntityRecord* record = find_entity(document->content(), entity);
    if (record == nullptr) {
        return;
    }
    original_ = *record;
    working_ = *record;
    valid_ = true;
}

bool EntityEdit::valid() const noexcept {
    return valid_;
}

EntityRecord& EntityEdit::value() noexcept {
    return working_;
}

ComponentRecord* EntityEdit::component(Guid id) noexcept {
    for (ComponentRecord& record : working_.components) {
        if (record.id == id) {
            return &record;
        }
    }
    return nullptr;
}

void EntityEdit::track(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || !valid_) {
        return;
    }
    EditTracker& tracker = context_->edits;
    const EditKey key{ImGui::GetItemID(), entity_};
    const bool live = change == DocumentChange::Node;

    if (ImGui::IsItemActivated()) {
        tracker.begin(key, original_);
    }
    if (ImGui::IsItemEdited()) {
        if (live) {
            document->preview_entity(entity_, working_);
        }
        if (!tracker.active(key)) {
            document->apply(std::make_unique<SetEntityCommand>(
                original_, working_, name, change));
            original_ = working_;
            return;
        }
    }
    if (ImGui::IsItemDeactivatedAfterEdit() && tracker.active(key)) {
        const EntityRecord before = tracker.entity_before();
        tracker.clear();
        if (!(before == working_)) {
            document->apply(std::make_unique<SetEntityCommand>(before, working_,
                                                               name, change));
        }
        original_ = working_;
    } else if (ImGui::IsItemDeactivated() && tracker.active(key)) {
        tracker.clear();
    }
}

void EntityEdit::commit(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || !valid_ || original_ == working_) {
        return;
    }
    document->apply(
        std::make_unique<SetEntityCommand>(original_, working_, name, change));
    original_ = working_;
}

InstanceEdit::InstanceEdit(EditorContext& context, Guid instance)
    : context_{&context}, instance_{instance} {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const PrefabInstanceRecord* record =
        find_instance(document->content(), instance);
    if (record == nullptr) {
        return;
    }
    original_ = *record;
    working_ = *record;
    valid_ = true;
}

bool InstanceEdit::valid() const noexcept {
    return valid_;
}

PrefabInstanceRecord& InstanceEdit::value() noexcept {
    return working_;
}

void InstanceEdit::track(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || !valid_) {
        return;
    }
    EditTracker& tracker = context_->edits;
    const EditKey key{ImGui::GetItemID(), instance_};
    const bool live = change == DocumentChange::Node;

    if (ImGui::IsItemActivated()) {
        tracker.begin(key, original_);
    }
    if (ImGui::IsItemEdited()) {
        if (live) {
            document->preview_instance(instance_, working_);
        }
        if (!tracker.active(key)) {
            document->apply(std::make_unique<SetInstanceCommand>(
                original_, working_, name, change));
            original_ = working_;
            return;
        }
    }
    if (ImGui::IsItemDeactivatedAfterEdit() && tracker.active(key)) {
        const PrefabInstanceRecord before = tracker.instance_before();
        tracker.clear();
        if (!(before == working_)) {
            document->apply(std::make_unique<SetInstanceCommand>(
                before, working_, name, change));
        }
        original_ = working_;
    } else if (ImGui::IsItemDeactivated() && tracker.active(key)) {
        tracker.clear();
    }
}

void InstanceEdit::commit(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || !valid_ || original_ == working_) {
        return;
    }
    document->apply(std::make_unique<SetInstanceCommand>(original_, working_,
                                                         name, change));
    original_ = working_;
}

} // namespace voxel::editor
