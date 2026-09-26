#pragma once

#include <cstdint>
#include <voxel/handle.hpp>

namespace voxel {

enum class SceneChangeKind : std::uint8_t {
    EntityCreated,
    ComponentAttached,
    ComponentRemoved,
    EntityDestroyQueued,
    EntityDestroyed,
    EntityActiveChanged,
    VoxelBodySplit,
};

enum class SceneComponentKind : std::uint8_t {
    None,
    Camera,
    VoxelGrid,
    VoxelBody,
    DirectionalLight,
    PointLight,
    SpotLight,
    RigidBody,
    StaticBody,
    AudioSource,
    AudioListener,
    AudioZone,
    AnimationPlayer,
    ParticleEmitter,
};

struct SceneComponentRef {
    SceneComponentKind kind{SceneComponentKind::None};
    std::uint32_t index{};
    std::uint32_t generation{};

    [[nodiscard]] constexpr bool valid() const noexcept {
        return kind != SceneComponentKind::None && generation != 0;
    }

    [[nodiscard]] constexpr bool
    operator==(const SceneComponentRef&) const noexcept = default;
};

template <class Tag>
[[nodiscard]] constexpr SceneComponentRef
component_ref(SceneComponentKind kind, Handle<Tag> handle) noexcept {
    return SceneComponentRef{kind, handle.index, handle.generation};
}

template <class Tag>
[[nodiscard]] constexpr bool refers_to(SceneComponentRef ref,
                                       SceneComponentKind kind,
                                       Handle<Tag> handle) noexcept {
    return ref == component_ref(kind, handle);
}

struct SceneChange {
    std::uint64_t sequence{};
    SceneChangeKind kind{};
    EntityHandle entity{};
    EntityHandle related{};
    SceneComponentRef component{};

    [[nodiscard]] constexpr bool
    operator==(const SceneChange&) const noexcept = default;
};

} // namespace voxel
