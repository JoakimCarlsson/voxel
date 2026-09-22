#include "subsystems/ui/ui_preview.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "viewport/viewport.hpp"

#include <algorithm>
#include <imgui.h>
#include <memory>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

[[nodiscard]] Rect2 letterboxed(const ViewportView& view, Vec2 reference) {
    const Vec2 panel{view.input_size.x, view.input_size.y};
    if (reference.x <= 0.0F || reference.y <= 0.0F) {
        return Rect2{{view.input_min.x, view.input_min.y}, panel};
    }
    const float scale = std::min(panel.x / reference.x, panel.y / reference.y);
    const Vec2 size = reference * scale;
    const Vec2 origin{view.input_min.x + (panel.x - size.x) * 0.5F,
                      view.input_min.y + (panel.y - size.y) * 0.5F};
    return Rect2{origin, size};
}

class UiPreview final : public FrameContribution {
  public:
    void update(EditorContext& context, const FrameInfo& frame) override {
        static_cast<void>(frame);
        if (context.scene == nullptr) {
            return;
        }
        ui::Ui& interface = context.scene->ui();
        interface.set_interactive(false);

        const ViewportView& view = context.viewport.view();
        if (view.input_size.x <= 0.0F || view.input_size.y <= 0.0F) {
            return;
        }
        const Vec2 reference{
            static_cast<float>(context.project.viewport_width),
            static_cast<float>(context.project.viewport_height)};
        const Rect2 area = letterboxed(view, reference);
        interface.set_viewport_rect(area);
        context.scene->resolve_ui_hierarchy();

        if (!interface.root().children().empty()) {
            ImGui::GetForegroundDrawList()->AddRect(
                ImVec2{area.left(), area.top()},
                ImVec2{area.right(), area.bottom()}, palette().border, 0.0F, 0,
                1.0F);
        }
    }
};

} // namespace

void register_ui_subsystem(SubsystemRegistry& registry) {
    registry.add_frame(std::make_unique<UiPreview>());
}

} // namespace voxel::editor
