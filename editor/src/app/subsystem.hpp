#pragma once

#include <memory>
#include <string_view>
#include <vector>
#include <voxel/entity_document.hpp>

namespace voxel::editor {

struct EditorContext;
class GizmoDraw;

struct ComponentTarget {
    Guid entity{};
    Guid component{};
};

class InspectorContribution {
  public:
    InspectorContribution() = default;
    virtual ~InspectorContribution() = default;

    InspectorContribution(const InspectorContribution&) = delete;
    InspectorContribution& operator=(const InspectorContribution&) = delete;

    [[nodiscard]] virtual std::string_view component_type() const noexcept = 0;
    virtual void inspect(EditorContext& context,
                         const ComponentTarget& target) = 0;
};

class GizmoContribution {
  public:
    GizmoContribution() = default;
    virtual ~GizmoContribution() = default;

    GizmoContribution(const GizmoContribution&) = delete;
    GizmoContribution& operator=(const GizmoContribution&) = delete;

    [[nodiscard]] virtual std::string_view component_type() const noexcept = 0;
    virtual void draw(const GizmoDraw& draw, EditorContext& context,
                      Guid entity, const ComponentRecord& component,
                      bool selected) const = 0;
};

class SubsystemRegistry final {
  public:
    void add_inspector(std::unique_ptr<InspectorContribution> contribution);
    void add_gizmo(std::unique_ptr<GizmoContribution> contribution);

    [[nodiscard]] InspectorContribution*
    inspector(std::string_view type) const noexcept;
    void draw_gizmos(const GizmoDraw& draw, EditorContext& context, Guid entity,
                     const ComponentRecord& component, bool selected) const;

  private:
    std::vector<std::unique_ptr<InspectorContribution>> inspectors_;
    std::vector<std::unique_ptr<GizmoContribution>> gizmos_;
};

void register_builtin_subsystems(SubsystemRegistry& registry);

} // namespace voxel::editor
