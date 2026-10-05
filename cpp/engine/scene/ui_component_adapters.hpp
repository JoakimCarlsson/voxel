#pragma once

#include <memory>
#include <string_view>
#include <voxel/component_adapter.hpp>

namespace voxel {

/**
 * @brief Creates the adapter that realizes a component type as a ui control.
 * @param key Component type key.
 * @return The adapter.
 */
[[nodiscard]] std::unique_ptr<ComponentAdapter>
make_ui_adapter(std::string_view key);

} // namespace voxel
