#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the voxel model inspector and the voxel body gizmo.
 * @param registry Registry receiving the contributions.
 */
void register_voxel_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
