#include "app/panel_registry.hpp"

#include "app/theme.hpp"

#include <imgui.h>
#include <utility>

namespace voxel::editor {

void PanelRegistry::add(std::string id, std::string title, bool* visible,
                        std::function<void(EditorContext&)> draw) {
    panels_.push_back(
        Panel{std::move(id), std::move(title), visible, std::move(draw)});
}

void PanelRegistry::draw_all(EditorContext& context) const {
    for (const Panel& panel : panels_) {
        if (panel.visible != nullptr && !*panel.visible) {
            continue;
        }
        if (ImGui::Begin(panel.title.c_str(), panel.visible)) {
            panel.draw(context);
        }
        ImGui::End();
    }
}

std::span<const Panel> PanelRegistry::panels() const noexcept {
    return panels_;
}

} // namespace voxel::editor
