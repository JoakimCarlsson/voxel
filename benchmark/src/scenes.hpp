#pragma once

#include <voxel/scene.hpp>

namespace voxel::bench {

/**
 * Destroys all entities, emitters, effects and bodies and resets the
 * environment, world volume and destruction settings.
 */
void clear_scene(Scene& scene);

} // namespace voxel::bench
