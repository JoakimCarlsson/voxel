#pragma once

#include <cstdint>
#include <voxel/handle.hpp>

namespace voxel {

/** The kind of structural change a scene recorded. */
enum class SceneChangeKind : std::uint8_t {
    EntityCreated,
    ComponentAttached,
    ComponentRemoved,
    EntityDestroyQueued,
    EntityDestroyed,
    EntityActiveChanged,
    VoxelBodySplit,
};

/** The kind of component a SceneComponentRef points at. */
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

/** A generational reference to a component of a given kind. */
struct SceneComponentRef {
    SceneComponentKind kind{SceneComponentKind::None};
    std::uint32_t index{};
    std::uint32_t generation{};

    /** @return True when the kind is set and the generation is nonzero. */
    [[nodiscard]] constexpr bool valid() const noexcept {
        return kind != SceneComponentKind::None && generation != 0;
    }

    /** @brief Compares kind, index and generation. */
    [[nodiscard]] constexpr bool
    operator==(const SceneComponentRef&) const noexcept = default;
};

/** @brief Builds a component reference from a typed handle. */
template <class Tag>
[[nodiscard]] constexpr SceneComponentRef
component_ref(SceneComponentKind kind, Handle<Tag> handle) noexcept {
    return SceneComponentRef{kind, handle.index, handle.generation};
}

/** @return True when the reference equals the one built from the kind and
 * handle. */
template <class Tag>
[[nodiscard]] constexpr bool refers_to(SceneComponentRef ref,
                                       SceneComponentKind kind,
                                       Handle<Tag> handle) noexcept {
    return ref == component_ref(kind, handle);
}

/** One recorded structural change with its sequence number. */
struct SceneChange {
    std::uint64_t sequence{};
    SceneChangeKind kind{};
    EntityHandle entity{};
    EntityHandle related{};
    SceneComponentRef component{};

    /** @brief Compares every field. */
    [[nodiscard]] constexpr bool
    operator==(const SceneChange&) const noexcept = default;
};

} // namespace voxel
