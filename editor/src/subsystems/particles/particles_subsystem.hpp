#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the particle emitter inspector and gizmo and the Particle
 * Effect panel.
 * @param registry Registry receiving the contributions.
 */
void register_particles_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
