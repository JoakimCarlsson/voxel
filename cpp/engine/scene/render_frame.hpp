#pragma once

#include "renderer/render_frame.hpp"

#include <voxel/scene.hpp>

namespace voxel {

/**
 * @brief Builds the per-frame render snapshot, which points into the scene's
 * storage.
 * @param scene Scene to snapshot; it must not change before the frame is drawn.
 * @param extent Size of the target the frame will be rendered at.
 * @return The snapshot of cameras, lights and voxel grids.
 */
[[nodiscard]] RenderFrame build_render_frame(const Scene& scene, Extent extent);

} // namespace voxel
