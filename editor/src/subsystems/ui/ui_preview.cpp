#include "subsystems/ui/ui_preview.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "viewport/viewport.hpp"

#include <memory>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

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
        interface.set_viewport_rect(
            Rect2{{view.image_min.x, view.image_min.y},
                  {view.image_size.x, view.image_size.y}});
        context.scene->resolve_ui_hierarchy();
    }
};

} // namespace

void register_ui_subsystem(SubsystemRegistry& registry) {
    registry.add_frame(std::make_unique<UiPreview>());
}

} // namespace voxel::editor
