#pragma once

#include "viewport/gizmo_draw.hpp"
#include "viewport/picking.hpp"

#include <cstdint>
#include <imgui.h>
#include <voxel/math.hpp>
#include <voxel/prefab.hpp>

namespace voxel::editor {

struct EditorContext;

enum class GizmoMode : std::uint8_t { Select, Move, Rotate };
enum class GizmoSpace : std::uint8_t { World, Local };

struct GizmoInput {
    bool hovered{false};
    ImVec2 pointer{};
    PickRay ray{};
    bool pressed{false};
    bool down{false};
    bool released{false};
};

class TransformGizmo final {
  public:
    [[nodiscard]] bool active() const noexcept;
    [[nodiscard]] bool hovered() const noexcept;
    void cancel() noexcept;

    bool update(EditorContext& context, const GizmoDraw& draw,
                const GizmoInput& input, GizmoMode mode, GizmoSpace space,
                std::int32_t node);

  private:
    enum class Handle : std::uint8_t { None, AxisX, AxisY, AxisZ, Screen };

    Handle hovered_{Handle::None};
    Handle dragging_{Handle::None};
    std::int32_t node_{-1};
    PrefabNode before_{};
    Vec3 grab_point_{};
    Vec3 grab_origin_{};
    Vec3 grab_node_origin_{};
    Basis grab_basis_{};
    float grab_angle_{};
};

} // namespace voxel::editor
