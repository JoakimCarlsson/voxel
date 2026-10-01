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

/** @brief Draws the inspector body for one component type. */
class InspectorContribution {
  public:
    /** @brief Creates a contribution. */
    InspectorContribution() = default;
    /** @brief Destroys the contribution. */
    virtual ~InspectorContribution() = default;

    InspectorContribution(const InspectorContribution&) = delete;
    InspectorContribution& operator=(const InspectorContribution&) = delete;

    /** @brief Returns the component type key this contribution handles. */
    [[nodiscard]] virtual std::string_view component_type() const noexcept = 0;
    /**
     * @brief Draws the editing controls of one component.
     * @param context Editor state.
     * @param target Component being inspected.
     */
    virtual void inspect(EditorContext& context,
                         const ComponentTarget& target) = 0;
};

/** @brief Draws viewport gizmos for one component type. */
class GizmoContribution {
  public:
    /** @brief Creates a contribution. */
    GizmoContribution() = default;
    /** @brief Destroys the contribution. */
    virtual ~GizmoContribution() = default;

    GizmoContribution(const GizmoContribution&) = delete;
    GizmoContribution& operator=(const GizmoContribution&) = delete;

    /** @brief Returns the component type key this contribution handles. */
    [[nodiscard]] virtual std::string_view component_type() const noexcept = 0;
    /**
     * @brief Draws the gizmo of one component.
     * @param draw Viewport drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Component to draw.
     * @param selected Whether the entity is selected.
     */
    virtual void draw(const GizmoDraw& draw, EditorContext& context,
                      Guid entity, const ComponentRecord& component,
                      bool selected) const = 0;
};

/** @brief Provides a dockable panel for a subsystem. */
class PanelContribution {
  public:
    /** @brief Creates a contribution. */
    PanelContribution() = default;
    /** @brief Destroys the contribution. */
    virtual ~PanelContribution() = default;

    PanelContribution(const PanelContribution&) = delete;
    PanelContribution& operator=(const PanelContribution&) = delete;

    /** @brief Returns the stable panel identifier. */
    [[nodiscard]] virtual std::string id() const = 0;
    /** @brief Returns the panel window title. */
    [[nodiscard]] virtual std::string title() const = 0;
    /** @brief Returns the visibility flag of the panel. */
    [[nodiscard]] virtual bool* visible() noexcept = 0;
    /**
     * @brief Draws the panel contents.
     * @param context Editor state.
     */
    virtual void draw(EditorContext& context) = 0;
};

/** @brief Pointer and modifier state of the viewport for one frame, given to
 * overlays. */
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

/** @brief Handles pointer input over the viewport before the transform tools
 * do. */
class OverlayContribution {
  public:
    /** @brief Creates a contribution. */
    OverlayContribution() = default;
    /** @brief Destroys the contribution. */
    virtual ~OverlayContribution() = default;

    OverlayContribution(const OverlayContribution&) = delete;
    OverlayContribution& operator=(const OverlayContribution&) = delete;

    /**
     * @brief Handles viewport input for this frame.
     * @param context Editor state.
     * @param input Viewport input.
     * @return True when the overlay consumed the input.
     */
    [[nodiscard]] virtual bool update(EditorContext& context,
                                      const OverlayInput& input) = 0;
};

/** @brief Runs per-frame work for a subsystem and learns of project and
 * document changes. */
class FrameContribution {
  public:
    /** @brief Creates a contribution. */
    FrameContribution() = default;
    /** @brief Destroys the contribution. */
    virtual ~FrameContribution() = default;

    FrameContribution(const FrameContribution&) = delete;
    FrameContribution& operator=(const FrameContribution&) = delete;

    /**
     * @brief Runs once per frame.
     * @param context Editor state.
     * @param frame Timing of the frame.
     */
    virtual void update(EditorContext& context, const FrameInfo& frame) = 0;
    /** @brief Called after a different project has been opened; does nothing by
     * default. */
    virtual void project_changed();
    /** @brief Called after a document has been closed; does nothing by default.
     */
    virtual void document_closed();
};

/** @brief Holds the contributions of every authored engine subsystem. */
class SubsystemRegistry final {
  public:
    /**
     * @brief Registers an inspector contribution; null is ignored.
     * @param contribution Contribution to take ownership of.
     */
    void add_inspector(std::unique_ptr<InspectorContribution> contribution);
    /**
     * @brief Registers a gizmo contribution; null is ignored.
     * @param contribution Contribution to take ownership of.
     */
    void add_gizmo(std::unique_ptr<GizmoContribution> contribution);
    /**
     * @brief Registers a panel contribution; null is ignored.
     * @param contribution Contribution to take ownership of.
     */
    void add_panel(std::unique_ptr<PanelContribution> contribution);
    /**
     * @brief Registers a frame contribution; null is ignored.
     * @param contribution Contribution to take ownership of.
     */
    void add_frame(std::unique_ptr<FrameContribution> contribution);
    /**
     * @brief Registers an overlay contribution; null is ignored.
     * @param contribution Contribution to take ownership of.
     */
    void add_overlay(std::unique_ptr<OverlayContribution> contribution);

    /**
     * @brief Finds the inspector contribution for a component type.
     * @param type Component type key.
     * @return The contribution, or nullptr.
     */
    [[nodiscard]] InspectorContribution*
    inspector(std::string_view type) const noexcept;
    /**
     * @brief Lets every gizmo contribution of the component's type draw it.
     * @param draw Viewport drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Component to draw.
     * @param selected Whether the entity is selected.
     */
    void draw_gizmos(const GizmoDraw& draw, EditorContext& context, Guid entity,
                     const ComponentRecord& component, bool selected) const;
    /**
     * @brief Tells whether a gizmo contribution exists for a component type.
     * @param type Component type key.
     */
    [[nodiscard]] bool has_gizmo(std::string_view type) const noexcept;
    /** @brief Returns the registered panel contributions. */
    [[nodiscard]] std::span<const std::unique_ptr<PanelContribution>>
    panels() const noexcept;
    /**
     * @brief Runs every frame contribution.
     * @param context Editor state.
     * @param frame Timing of the frame.
     */
    void update_frame(EditorContext& context, const FrameInfo& frame) const;
    /**
     * @brief Runs every overlay contribution.
     * @param context Editor state.
     * @param input Viewport input.
     * @return True when any overlay consumed the input.
     */
    [[nodiscard]] bool update_overlays(EditorContext& context,
                                       const OverlayInput& input) const;
    /** @brief Notifies every frame contribution that a project was opened. */
    void project_changed() const;
    /** @brief Notifies every frame contribution that a document was closed. */
    void document_closed() const;

  private:
    std::vector<std::unique_ptr<InspectorContribution>> inspectors_;
    std::vector<std::unique_ptr<GizmoContribution>> gizmos_;
    std::vector<std::unique_ptr<PanelContribution>> panels_;
    std::vector<std::unique_ptr<FrameContribution>> frames_;
    std::vector<std::unique_ptr<OverlayContribution>> overlays_;
};

/**
 * @brief Registers the camera, light, voxel, audio, animation, particles and
 * interface subsystems.
 * @param registry Registry to fill.
 */
void register_builtin_subsystems(SubsystemRegistry& registry);

} // namespace voxel::editor
