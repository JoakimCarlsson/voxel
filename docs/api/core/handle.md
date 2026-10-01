# Handles

```cpp
#include <voxel/handle.hpp>
```

Everything a [Scene](../scene/scene.md) owns is addressed by a handle rather
than a pointer or an index. A handle is two 32-bit values: an index into the
scene's storage and a generation counter.

Destroying an object increments the generation of its slot. A later creation
may reuse the index, but the generation differs, so a handle kept from before
the destroy is detected as stale instead of silently addressing the new object.
That is what makes it safe to store handles across frames while references
stay valid only until the next create or destroy.

## `Handle<Tag>`

| Member | Notes |
| --- | --- |
| `std::uint32_t index` | Slot in the scene's storage. |
| `std::uint32_t generation` | 0 for a default-constructed handle, which is never valid. |
| `bool valid() const noexcept` | `constexpr`. True when the generation is non-zero. Does not prove the object still exists; ask the scene. |
| `operator==` | `constexpr`, defaulted. |

The `Tag` parameter exists only to keep handle types distinct, so a
`CameraHandle` cannot be passed where a `PointLightHandle` is expected. Tags
are declared, never defined.

## Aliases

| Alias | Refers to |
| --- | --- |
| `EntityHandle` | [`Entity`](../scene/entity.md) |
| `CameraHandle` | [`Camera`](../scene/camera.md) |
| `VoxelGridHandle` | [`VoxelGrid`](../voxel/voxel-grid.md) |
| `DirectionalLightHandle` | [`DirectionalLight`](../scene/light.md) |
| `PointLightHandle` | [`PointLight`](../scene/light.md) |
| `SpotLightHandle` | [`SpotLight`](../scene/light.md) |
| `RigidBodyHandle` | [`RigidBody`](../physics/rigid-body.md) |
| `StaticBodyHandle` | [`StaticBody`](../physics/static-body.md) |
| `VoxelBodyHandle` | [`Voxel body`](../voxel/voxel-body.md) |
| `AudioClipHandle` | [`AudioClip`](../audio/audio-clip.md) |
| `AudioResourceHandle` | [An audio resource](../audio/audio-resource.md) |
| `AudioSourceHandle` | [`AudioSource`](../audio/audio-world.md) |
| `AudioListenerHandle` | [`AudioListener`](../audio/audio-world.md) |
| `AudioPlaybackHandle` | One playback voice |
| `AudioZoneHandle` | [`AudioZone`](../audio/audio-zone.md) |
| `AnimationClipHandle` | [An animation clip](../scene/animation-clip.md) loaded into an `AnimationWorld` |
| `AnimationPlayerHandle` | [`AnimationPlayer`](../scene/animation.md) |
| `ParticleEffectHandle` | [A particle effect](../scene/particle-effect.md) loaded into a `ParticleWorld` |
| `ParticleEmitterHandle` | [`ParticleEmitter`](../scene/particles.md) |

## Checking validity

`valid()` only says the handle is not default-constructed. To know whether the
object still exists, ask the scene:

```cpp
if (scene.has_point_light(handle)) {
    scene.point_light(handle).set_energy(0.5F);
}
```

Accessing a stale handle throws `std::out_of_range`, so the check is only
needed where a stale handle is expected.

## Example

```cpp
voxel::PointLightHandle handle = scene.create_point_light();
scene.destroy_point_light(handle);

const voxel::PointLightHandle reused = scene.create_point_light();
// reused.index == handle.index, reused.generation != handle.generation
// scene.has_point_light(handle) is false
```

See also: [Scene](../scene/scene.md).
