#pragma once

#include <cstdint>
#include <memory>
#include <string_view>
#include <vector>
#include <voxel/prefab.hpp>

namespace voxel::editor {

struct EditorContext;
class GizmoDraw;

class InspectorContribution {
  public:
    InspectorContribution() = default;
    virtual ~InspectorContribution() = default;

    InspectorContribution(const InspectorContribution&) = delete;
    InspectorContribution& operator=(const InspectorContribution&) = delete;

    [[nodiscard]] virtual std::string_view title() const noexcept = 0;
    [[nodiscard]] virtual bool
    can_handle(const PrefabNode& node) const noexcept = 0;
    virtual void inspect(EditorContext& context, std::int32_t node) = 0;
};

class GizmoContribution {
  public:
    GizmoContribution() = default;
    virtual ~GizmoContribution() = default;

    GizmoContribution(const GizmoContribution&) = delete;
    GizmoContribution& operator=(const GizmoContribution&) = delete;

    [[nodiscard]] virtual bool
    can_handle(const PrefabNode& node) const noexcept = 0;
    virtual void draw(const GizmoDraw& draw, EditorContext& context,
                      std::int32_t node, bool selected) const = 0;
};

class SubsystemRegistry final {
  public:
    void add_inspector(std::unique_ptr<InspectorContribution> contribution);
    void add_gizmo(std::unique_ptr<GizmoContribution> contribution);

    void inspect(EditorContext& context, std::int32_t node,
                 const PrefabNode& source);
    void draw_gizmos(const GizmoDraw& draw, EditorContext& context,
                     std::int32_t node, const PrefabNode& source,
                     bool selected) const;

  private:
    std::vector<std::unique_ptr<InspectorContribution>> inspectors_;
    std::vector<std::unique_ptr<GizmoContribution>> gizmos_;
};

void register_builtin_subsystems(SubsystemRegistry& registry);

} // namespace voxel::editor
