#pragma once

#include "app/editor_context.hpp"
#include "document/command.hpp"

#include <cstdint>
#include <imgui.h>
#include <span>
#include <string>
#include <string_view>
#include <voxel/math.hpp>
#include <voxel/prefab.hpp>

namespace voxel::editor {

struct EditKey {
    ImGuiID id{};
    std::int32_t node{-1};

    [[nodiscard]] bool operator==(const EditKey&) const noexcept = default;
};

class EditTracker final {
  public:
    void begin(EditKey key, const PrefabNode& before);
    [[nodiscard]] bool active(EditKey key) const noexcept;
    [[nodiscard]] const PrefabNode& before() const noexcept;
    void clear() noexcept;

  private:
    EditKey key_{};
    PrefabNode before_;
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

[[nodiscard]] Vec3 euler_degrees_from_basis(const Basis& basis) noexcept;
[[nodiscard]] Basis basis_from_euler_degrees(Vec3 euler) noexcept;

class NodeEdit final {
  public:
    NodeEdit(EditorContext& context, std::int32_t node);

    [[nodiscard]] PrefabNode& value() noexcept;
    [[nodiscard]] std::int32_t node() const noexcept;
    void track(const char* name, DocumentChange change = DocumentChange::Node);
    void commit(const char* name,
                DocumentChange change = DocumentChange::Structure);

  private:
    EditorContext* context_{};
    std::int32_t node_{-1};
    PrefabNode original_;
    PrefabNode working_;
};

} // namespace voxel::editor
