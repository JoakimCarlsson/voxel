#pragma once

#include "renderer/render_frame.hpp"

#include <voxel/scene.hpp>

namespace voxel {

[[nodiscard]] RenderFrame build_render_frame(const Scene& scene, Extent extent);

} // namespace voxel
