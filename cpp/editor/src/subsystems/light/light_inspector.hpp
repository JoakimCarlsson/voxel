#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the directional, point and spot light gizmos.
 * @param registry Registry receiving the contributions.
 */
void register_light_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
