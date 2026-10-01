#include "subsystems/ui/ui_preview.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "subsystems/ui/ui_layout.hpp"
#include "viewport/viewport.hpp"

#include <memory>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

/** Keeps the scene's user interface non-interactive and laid out over the
 * letterboxed viewport. */
class UiPreview final : public FrameContribution {
  public:
    /**
     * @brief Sets the UI viewport rectangle from the viewport view and resolves
     * the control hierarchy.
     * @param context Editor state.
     * @param frame Frame timing, unused.
     */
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
        interface.set_viewport_rect(letterboxed_rect(
            Vec2{view.input_min.x, view.input_min.y},
            Vec2{view.input_size.x, view.input_size.y},
            Vec2{static_cast<float>(context.project.viewport_width),
                 static_cast<float>(context.project.viewport_height)}));
        context.scene->resolve_ui_hierarchy();
    }
};

} // namespace

std::unique_ptr<FrameContribution> make_ui_preview() {
    return std::make_unique<UiPreview>();
}

} // namespace voxel::editor
