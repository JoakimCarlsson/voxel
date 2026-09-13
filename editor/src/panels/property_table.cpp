#include "panels/property_table.hpp"

#include "app/theme.hpp"
#include "document/document.hpp"
#include "document/prefab_edit.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <utility>

namespace voxel::editor {
namespace {

constexpr float label_column_ratio = 0.38F;
constexpr std::size_t text_capacity = 256;

constexpr std::array<ImU32, 3> axis_colors() noexcept {
    return {palette().axis_x, palette().axis_y, palette().axis_z};
}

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

} // namespace

void EditTracker::begin(EditKey key, const PrefabNode& before) {
    key_ = key;
    before_ = before;
    active_ = true;
}

bool EditTracker::active(EditKey key) const noexcept {
    return active_ && key_ == key;
}

const PrefabNode& EditTracker::before() const noexcept {
    return before_;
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

Vec3 euler_degrees_from_basis(const Basis& basis) noexcept {
    const float pitch = std::asin(std::clamp(-basis.x.z, -1.0F, 1.0F));
    const float roll = std::atan2(basis.y.z, basis.z.z);
    const float yaw = std::atan2(basis.x.y, basis.x.x);
    return Vec3{degrees(roll), degrees(pitch), degrees(yaw)};
}

Basis basis_from_euler_degrees(Vec3 euler) noexcept {
    const Quat around_x =
        quat_from_axis_angle(Vec3{1.0F, 0.0F, 0.0F}, radians(euler.x));
    const Quat around_y =
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(euler.y));
    const Quat around_z =
        quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(euler.z));
    return basis_from_quat(normalize(around_z * around_y * around_x));
}

NodeEdit::NodeEdit(EditorContext& context, std::int32_t node)
    : context_{&context}, node_{node} {
    Document* document = context.document();
    if (document != nullptr && is_valid_node(document->prefab(), node)) {
        original_ = document->prefab().nodes()[static_cast<std::size_t>(node)];
        working_ = original_;
    }
}

PrefabNode& NodeEdit::value() noexcept {
    return working_;
}

std::int32_t NodeEdit::node() const noexcept {
    return node_;
}

void NodeEdit::track(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || node_ < 0) {
        return;
    }
    EditTracker& tracker = context_->edits;
    const EditKey key{ImGui::GetItemID(), node_};
    const bool live = change == DocumentChange::Node;

    if (ImGui::IsItemActivated()) {
        tracker.begin(key, original_);
    }
    if (ImGui::IsItemEdited()) {
        if (live) {
            document->preview_node(node_, working_);
        }
        if (!tracker.active(key)) {
            document->apply(std::make_unique<SetNodeCommand>(
                node_, original_, working_, name, change));
            original_ = working_;
            return;
        }
    }
    if (ImGui::IsItemDeactivatedAfterEdit() && tracker.active(key)) {
        const PrefabNode before = tracker.before();
        tracker.clear();
        if (!(before == working_)) {
            document->apply(std::make_unique<SetNodeCommand>(
                node_, before, working_, name, change));
        }
        original_ = working_;
    } else if (ImGui::IsItemDeactivated() && tracker.active(key)) {
        tracker.clear();
    }
}

void NodeEdit::commit(const char* name, DocumentChange change) {
    Document* document = context_->document();
    if (document == nullptr || node_ < 0 || original_ == working_) {
        return;
    }
    document->apply(std::make_unique<SetNodeCommand>(node_, original_, working_,
                                                     name, change));
    original_ = working_;
}

} // namespace voxel::editor
