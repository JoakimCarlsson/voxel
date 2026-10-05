#pragma once

#include <cstdint>

namespace voxel {

/** @brief A generational index naming an object of a kind. */
template <class Tag> struct Handle {
    std::uint32_t index{};
    std::uint32_t generation{};

    /**
     * @brief Tells whether the handle was issued.
     * @return True when the generation is nonzero.
     */
    [[nodiscard]] constexpr bool valid() const noexcept {
        return generation != 0;
    }

    /**
     * @brief Compares handles.
     * @return True when index and generation are equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const Handle&) const noexcept = default;
};

struct CameraTag;
struct EntityTag;
struct VoxelGridTag;
struct DirectionalLightTag;
struct PointLightTag;
struct SpotLightTag;
struct RigidBodyTag;
struct StaticBodyTag;
struct VoxelBodyTag;
struct AudioClipTag;
struct AudioResourceTag;
struct AudioSourceTag;
struct AudioListenerTag;
struct AudioPlaybackTag;
struct AudioZoneTag;
struct AnimationClipTag;
struct AnimationPlayerTag;
struct ParticleEffectTag;
struct ParticleEmitterTag;

using CameraHandle = Handle<CameraTag>;
using EntityHandle = Handle<EntityTag>;
using VoxelGridHandle = Handle<VoxelGridTag>;
using DirectionalLightHandle = Handle<DirectionalLightTag>;
using PointLightHandle = Handle<PointLightTag>;
using SpotLightHandle = Handle<SpotLightTag>;
using RigidBodyHandle = Handle<RigidBodyTag>;
using StaticBodyHandle = Handle<StaticBodyTag>;
using VoxelBodyHandle = Handle<VoxelBodyTag>;
using AudioClipHandle = Handle<AudioClipTag>;
using AudioResourceHandle = Handle<AudioResourceTag>;
using AudioSourceHandle = Handle<AudioSourceTag>;
using AudioListenerHandle = Handle<AudioListenerTag>;
using AudioPlaybackHandle = Handle<AudioPlaybackTag>;
using AudioZoneHandle = Handle<AudioZoneTag>;
using AnimationClipHandle = Handle<AnimationClipTag>;
using AnimationPlayerHandle = Handle<AnimationPlayerTag>;
using ParticleEffectHandle = Handle<ParticleEffectTag>;
using ParticleEmitterHandle = Handle<ParticleEmitterTag>;

} // namespace voxel
