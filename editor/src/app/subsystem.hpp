#pragma once

#include "app/authoring.hpp"

#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel {
struct FrameInfo;
} // namespace voxel

namespace voxel::editor {

struct EditorContext;
class GizmoDraw;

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

class PanelContribution {
  public:
    PanelContribution() = default;
    virtual ~PanelContribution() = default;

    PanelContribution(const PanelContribution&) = delete;
    PanelContribution& operator=(const PanelContribution&) = delete;

    [[nodiscard]] virtual std::string id() const = 0;
    [[nodiscard]] virtual std::string title() const = 0;
    [[nodiscard]] virtual bool* visible() noexcept = 0;
    virtual void draw(EditorContext& context) = 0;
};

struct OverlayInput {
    Vec2 pointer{};
    bool hovered{false};
    bool pressed{false};
    bool down{false};
    bool released{false};
    bool cancel{false};
    bool control{false};
    bool shift{false};
    bool alt{false};
};

class OverlayContribution {
  public:
    OverlayContribution() = default;
    virtual ~OverlayContribution() = default;

    OverlayContribution(const OverlayContribution&) = delete;
    OverlayContribution& operator=(const OverlayContribution&) = delete;

    [[nodiscard]] virtual bool update(EditorContext& context,
                                      const OverlayInput& input) = 0;
};

class FrameContribution {
  public:
    FrameContribution() = default;
    virtual ~FrameContribution() = default;

    FrameContribution(const FrameContribution&) = delete;
    FrameContribution& operator=(const FrameContribution&) = delete;

    virtual void update(EditorContext& context, const FrameInfo& frame) = 0;
    virtual void project_changed();
    virtual void document_closed();
};

class SubsystemRegistry final {
  public:
    void add_inspector(std::unique_ptr<InspectorContribution> contribution);
    void add_gizmo(std::unique_ptr<GizmoContribution> contribution);
    void add_panel(std::unique_ptr<PanelContribution> contribution);
    void add_frame(std::unique_ptr<FrameContribution> contribution);
    void add_overlay(std::unique_ptr<OverlayContribution> contribution);

    [[nodiscard]] InspectorContribution*
    inspector(std::string_view type) const noexcept;
    void draw_gizmos(const GizmoDraw& draw, EditorContext& context, Guid entity,
                     const ComponentRecord& component, bool selected) const;
    [[nodiscard]] bool has_gizmo(std::string_view type) const noexcept;
    [[nodiscard]] std::span<const std::unique_ptr<PanelContribution>>
    panels() const noexcept;
    void update_frame(EditorContext& context, const FrameInfo& frame) const;
    [[nodiscard]] bool update_overlays(EditorContext& context,
                                       const OverlayInput& input) const;
    void project_changed() const;
    void document_closed() const;

  private:
    std::vector<std::unique_ptr<InspectorContribution>> inspectors_;
    std::vector<std::unique_ptr<GizmoContribution>> gizmos_;
    std::vector<std::unique_ptr<PanelContribution>> panels_;
    std::vector<std::unique_ptr<FrameContribution>> frames_;
    std::vector<std::unique_ptr<OverlayContribution>> overlays_;
};

void register_builtin_subsystems(SubsystemRegistry& registry);

} // namespace voxel::editor
