#pragma once

#include <memory>

namespace voxel::editor {

class OverlayContribution;

[[nodiscard]] std::unique_ptr<OverlayContribution> make_ui_canvas();

} // namespace voxel::editor
