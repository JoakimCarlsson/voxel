#pragma once

#include <memory>

namespace voxel::editor {

class OverlayContribution;

/**
 * @brief Creates the overlay that draws and edits the scene's UI controls in
 * the viewport.
 * @return The new contribution.
 */
[[nodiscard]] std::unique_ptr<OverlayContribution> make_ui_canvas();

} // namespace voxel::editor
