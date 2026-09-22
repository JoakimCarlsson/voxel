#pragma once

#include <memory>

namespace voxel::editor {

class FrameContribution;

[[nodiscard]] std::unique_ptr<FrameContribution> make_ui_preview();

} // namespace voxel::editor
