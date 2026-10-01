#include "scenes.hpp"

#include <vector>

namespace voxel::bench {

namespace {

template <typename Handle>
/**
 * Copies a span of handles so the scene can be mutated while iterating.
 */
std::vector<Handle> copy_of(std::span<const Handle> handles) {
    return {handles.begin(), handles.end()};
}

} // namespace

void clear_scene(Scene& scene) {
    for (const EntityHandle entity : copy_of(scene.entities())) {
        if (scene.has_entity(entity)) {
            scene.destroy_entity(entity);
        }
    }
    for (const ParticleEmitterHandle emitter :
         copy_of(scene.particle_emitters())) {
        scene.destroy_particle_emitter(emitter);
    }
    for (const ParticleEffectHandle effect :
         copy_of(scene.particles().effects())) {
        scene.particles().destroy_effect(effect);
    }
    for (const RigidBodyHandle body : copy_of(scene.rigid_bodies())) {
        scene.destroy_rigid_body(body);
    }
    for (const StaticBodyHandle body : copy_of(scene.static_bodies())) {
        scene.destroy_static_body(body);
    }
    scene.environment() = Environment{};
    scene.world_volume() = WorldVolume{};
    scene.destruction_settings() = DestructionSettings{};
}

} // namespace voxel::bench
