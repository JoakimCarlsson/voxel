#pragma once

#include <memory>

namespace voxel::editor {

class FrameContribution;

/**
 * @brief Creates the frame contribution that lays out the scene's UI inside the
 * viewport.
 * @return The new contribution.
 */
[[nodiscard]] std::unique_ptr<FrameContribution> make_ui_preview();

} // namespace voxel::editor
