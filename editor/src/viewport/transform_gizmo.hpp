#pragma once

#include "viewport/gizmo_draw.hpp"
#include "viewport/picking.hpp"

#include <cstdint>
#include <imgui.h>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

struct EditorContext;

/** @brief The active viewport tool. */
enum class GizmoMode : std::uint8_t { Select, Move, Rotate };
/** @brief Whether gizmo axes follow the world or the selected node. */
enum class GizmoSpace : std::uint8_t { World, Local };

/** @brief Pointer and key state for one frame of gizmo interaction, with the
 * picking ray under the pointer. */
struct GizmoInput {
    bool hovered{false};
    ImVec2 pointer{};
    PickRay ray{};
    bool pressed{false};
    bool down{false};
    bool released{false};
    bool cancel{false};
    std::int32_t constrain_axis{-1};
    bool constrain_plane{false};
};

/** @brief The move and rotate handles of the selected node, with drag state;
 * edits go through the document as one undo entry per drag. */
class TransformGizmo final {
  public:
    /** @brief Tells whether a handle is being dragged. */
    [[nodiscard]] bool active() const noexcept;
    /** @brief Tells whether the pointer is over a handle. */
    [[nodiscard]] bool hovered() const noexcept;
    /** @brief Ends any drag and hover without touching the document. */
    void cancel() noexcept;

    /**
     * @brief Hovers, drags and draws the handles for one frame; a drag previews
     * the transform live and commits it on release, or restores it on cancel.
     * @param context Editor state.
     * @param draw Drawing helper for the viewport.
     * @param input Pointer and key state.
     * @param mode Move or Rotate; Select shows nothing.
     * @param space Axis frame.
     * @param node Node to manipulate.
     * @return True when the gizmo consumed the pointer this frame.
     */
    bool update(EditorContext& context, const GizmoDraw& draw,
                const GizmoInput& input, GizmoMode mode, GizmoSpace space,
                Guid node);

  private:
    /** @brief One draggable part of the gizmo: an axis, an axis-normal plane,
     * or the screen plane. */
    enum class Handle : std::uint8_t {
        None,
        AxisX,
        AxisY,
        AxisZ,
        PlaneX,
        PlaneY,
        PlaneZ,
        Screen,
    };

    /**
     * @brief Returns the axis index of an axis or plane handle, or -1 for
     * others.
     * @param handle Handle to inspect.
     */
    [[nodiscard]] static constexpr int handle_axis(Handle handle) noexcept {
        const auto value = static_cast<std::uint8_t>(handle);
        if (value >= static_cast<std::uint8_t>(Handle::AxisX) &&
            value <= static_cast<std::uint8_t>(Handle::AxisZ)) {
            return value - static_cast<std::uint8_t>(Handle::AxisX);
        }
        if (value >= static_cast<std::uint8_t>(Handle::PlaneX) &&
            value <= static_cast<std::uint8_t>(Handle::PlaneZ)) {
            return value - static_cast<std::uint8_t>(Handle::PlaneX);
        }
        return -1;
    }

    /**
     * @brief Tells whether a handle is an axis-normal plane.
     * @param handle Handle to inspect.
     */
    [[nodiscard]] static constexpr bool
    handle_is_plane(Handle handle) noexcept {
        const auto value = static_cast<std::uint8_t>(handle);
        return value >= static_cast<std::uint8_t>(Handle::PlaneX) &&
               value <= static_cast<std::uint8_t>(Handle::PlaneZ);
    }

    /**
     * @brief Records where the pointer grabbed the active handle, so the drag
     * measures from there.
     * @param ray Pointer ray at the grab.
     * @param mode Current tool.
     */
    void anchor(const PickRay& ray, GizmoMode mode) noexcept;

    Handle hovered_{Handle::None};
    Handle dragging_{Handle::None};
    Guid node_{};
    Transform before_{};
    Vec3 grab_point_{};
    Vec3 grab_origin_{};
    Vec3 grab_node_origin_{};
    Vec3 grab_normal_{};
    Basis grab_basis_{};
    float grab_angle_{};
};

} // namespace voxel::editor
