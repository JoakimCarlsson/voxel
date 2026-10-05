#pragma once

#include <voxel/component_type.hpp>

namespace voxel {

/**
 * @brief Registers the component types that realize ui controls.
 * @param registry Registry that receives the ui component types.
 */
void register_ui_component_types(ComponentRegistry& registry);

} // namespace voxel
