#pragma once

#include <cstdint>
#include <stdexcept>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/ui_control.hpp>

namespace voxel {

/** Generation-checked map from a component handle to the entity that owns it.
 */
template <class Tag> class ComponentOwners final {
  public:
    /**
     * @brief Records the owner of a component.
     * @param handle Component handle.
     * @param owner Entity that owns the component.
     */
    void set(Handle<Tag> handle, EntityHandle owner) {
        if (entries_.size() <= handle.index) {
            entries_.resize(handle.index + 1);
        }
        entries_[handle.index] = Entry{handle.generation, owner};
    }

    /**
     * @brief Forgets the owner of a component; stale handles are ignored.
     * @param handle Component handle.
     */
    void clear(Handle<Tag> handle) noexcept {
        if (handle.index < entries_.size() &&
            entries_[handle.index].generation == handle.generation) {
            entries_[handle.index] = Entry{};
        }
    }

    /**
     * @brief Looks up the owner of a component.
     * @param handle Component handle.
     * @return The owning entity, or an invalid handle if unknown.
     */
    [[nodiscard]] EntityHandle owner(Handle<Tag> handle) const noexcept {
        if (!handle.valid() || handle.index >= entries_.size() ||
            entries_[handle.index].generation != handle.generation) {
            return {};
        }
        return entries_[handle.index].owner;
    }

  private:
    /** An owner tagged with the component generation. */
    struct Entry {
        std::uint32_t generation{};
        EntityHandle owner{};
    };

    std::vector<Entry> entries_;
};

/** Handles of the built-in components attached to one entity. */
struct EntityComponents {
    CameraHandle camera{};
    VoxelGridHandle voxel_grid{};
    VoxelBodyHandle voxel_body{};
    DirectionalLightHandle directional_light{};
    PointLightHandle point_light{};
    SpotLightHandle spot_light{};
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    AudioSourceHandle audio_source{};
    AudioListenerHandle audio_listener{};
    AudioZoneHandle audio_zone{};
    AnimationPlayerHandle animation_player{};
    ParticleEmitterHandle particle_emitter{};
    ui::Control* ui_control{};
};

/** Generation-checked table of per-entity component handles. */
class EntityComponentTable final {
  public:
    /**
     * @brief Creates an empty component set for an entity, replacing any
     * previous one.
     * @param entity Entity to track.
     */
    void add(EntityHandle entity) {
        if (slots_.size() <= entity.index) {
            slots_.resize(entity.index + 1);
        }
        slots_[entity.index] = Slot{entity.generation, EntityComponents{}};
    }

    /**
     * @brief Drops the component set of an entity; stale handles are ignored.
     * @param entity Entity to forget.
     */
    void remove(EntityHandle entity) noexcept {
        if (entity.index < slots_.size() &&
            slots_[entity.index].generation == entity.generation) {
            slots_[entity.index] = Slot{};
        }
    }

    /**
     * @brief Looks up the component set of an entity.
     * @param entity Entity to look up.
     * @return The set, or nullptr if the handle is not live.
     */
    [[nodiscard]] EntityComponents* find(EntityHandle entity) noexcept {
        if (!live(entity)) {
            return nullptr;
        }
        return &slots_[entity.index].components;
    }

    /** @copydoc find(EntityHandle) */
    [[nodiscard]] const EntityComponents*
    find(EntityHandle entity) const noexcept {
        if (!live(entity)) {
            return nullptr;
        }
        return &slots_[entity.index].components;
    }

    /**
     * @brief Looks up the component set of an entity.
     * @param entity Entity to look up.
     * @return The set.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] EntityComponents& at(EntityHandle entity) {
        EntityComponents* found = find(entity);
        if (found == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live entity"};
        }
        return *found;
    }

    /** @copydoc at(EntityHandle) */
    [[nodiscard]] const EntityComponents& at(EntityHandle entity) const {
        const EntityComponents* found = find(entity);
        if (found == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live entity"};
        }
        return *found;
    }

  private:
    /** A component set tagged with the entity generation. */
    struct Slot {
        std::uint32_t generation{};
        EntityComponents components;
    };

    /** @brief Returns whether the handle refers to a tracked entity. */
    [[nodiscard]] bool live(EntityHandle entity) const noexcept {
        return entity.valid() && entity.index < slots_.size() &&
               slots_[entity.index].generation == entity.generation;
    }

    std::vector<Slot> slots_;
};

} // namespace voxel
