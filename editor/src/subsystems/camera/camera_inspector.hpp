#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the camera gizmo.
 * @param registry Registry receiving the contributions.
 */
void register_camera_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
