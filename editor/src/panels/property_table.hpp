#pragma once

#include "app/editor_context.hpp"
#include "document/command.hpp"

#include <imgui.h>
#include <span>
#include <string>
#include <string_view>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

struct EditKey {
    ImGuiID id{};
    Guid node{};

    [[nodiscard]] bool operator==(const EditKey&) const noexcept = default;
};

class EditTracker final {
  public:
    void begin(EditKey key, const EntityRecord& before);
    void begin(EditKey key, const PrefabInstanceRecord& before);
    [[nodiscard]] bool active(EditKey key) const noexcept;
    [[nodiscard]] const EntityRecord& entity_before() const noexcept;
    [[nodiscard]] const PrefabInstanceRecord& instance_before() const noexcept;
    void clear() noexcept;

  private:
    EditKey key_{};
    EntityRecord entity_before_;
    PrefabInstanceRecord instance_before_;
    bool active_{false};
};

bool begin_property_table(const char* id);
void end_property_table();
void property_label(const char* label);

bool property_text(const char* label, std::string& value);
bool property_float(const char* label, float& value, float speed, float low,
                    float high, const char* format = "%.3f");
bool property_vector(const char* label, Vec3& value, float speed);
bool property_rotation(const char* label, Vec3& euler_degrees);
bool property_color(const char* label, Color& value);
bool property_checkbox(const char* label, bool& value);
bool property_combo(const char* label, int& value,
                    std::span<const char* const> items);
bool property_path(const char* label, std::string& value,
                   const char* hint = nullptr);
void property_readonly(const char* label, std::string_view value);

bool property_value_row(EditorContext& context,
                        const PropertyDescriptor& descriptor,
                        PropertyValue& value);

[[nodiscard]] Vec3 euler_degrees_from_basis(const Basis& basis) noexcept;
[[nodiscard]] Basis basis_from_euler_degrees(Vec3 euler) noexcept;

class EntityEdit final {
  public:
    EntityEdit(EditorContext& context, Guid entity);

    [[nodiscard]] bool valid() const noexcept;
    [[nodiscard]] EntityRecord& value() noexcept;
    [[nodiscard]] ComponentRecord* component(Guid id) noexcept;
    void track(const char* name, DocumentChange change = DocumentChange::Node);
    void commit(const char* name,
                DocumentChange change = DocumentChange::Structure);

  private:
    EditorContext* context_{};
    Guid entity_{};
    bool valid_{false};
    EntityRecord original_;
    EntityRecord working_;
};

class InstanceEdit final {
  public:
    InstanceEdit(EditorContext& context, Guid instance);

    [[nodiscard]] bool valid() const noexcept;
    [[nodiscard]] PrefabInstanceRecord& value() noexcept;
    void track(const char* name, DocumentChange change = DocumentChange::Node);
    void commit(const char* name,
                DocumentChange change = DocumentChange::Structure);

  private:
    EditorContext* context_{};
    Guid instance_{};
    bool valid_{false};
    PrefabInstanceRecord original_;
    PrefabInstanceRecord working_;
};

} // namespace voxel::editor
