#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the animation player inspector and the Animation panel.
 * @param registry Registry receiving the contributions.
 */
void register_animation_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
