#pragma once

#include <voxel/app.hpp>
#include <voxel/window.hpp>

namespace voxel {

[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);

} // namespace voxel
