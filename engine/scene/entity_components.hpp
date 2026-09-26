#pragma once

#include <cstdint>
#include <stdexcept>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/ui_control.hpp>

namespace voxel {

template <class Tag> class ComponentOwners final {
  public:
    void set(Handle<Tag> handle, EntityHandle owner) {
        if (entries_.size() <= handle.index) {
            entries_.resize(handle.index + 1);
        }
        entries_[handle.index] = Entry{handle.generation, owner};
    }

    void clear(Handle<Tag> handle) noexcept {
        if (handle.index < entries_.size() &&
            entries_[handle.index].generation == handle.generation) {
            entries_[handle.index] = Entry{};
        }
    }

    [[nodiscard]] EntityHandle owner(Handle<Tag> handle) const noexcept {
        if (!handle.valid() || handle.index >= entries_.size() ||
            entries_[handle.index].generation != handle.generation) {
            return {};
        }
        return entries_[handle.index].owner;
    }

  private:
    struct Entry {
        std::uint32_t generation{};
        EntityHandle owner{};
    };

    std::vector<Entry> entries_;
};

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

class EntityComponentTable final {
  public:
    void add(EntityHandle entity) {
        if (slots_.size() <= entity.index) {
            slots_.resize(entity.index + 1);
        }
        slots_[entity.index] = Slot{entity.generation, EntityComponents{}};
    }

    void remove(EntityHandle entity) noexcept {
        if (entity.index < slots_.size() &&
            slots_[entity.index].generation == entity.generation) {
            slots_[entity.index] = Slot{};
        }
    }

    [[nodiscard]] EntityComponents* find(EntityHandle entity) noexcept {
        if (!live(entity)) {
            return nullptr;
        }
        return &slots_[entity.index].components;
    }

    [[nodiscard]] const EntityComponents*
    find(EntityHandle entity) const noexcept {
        if (!live(entity)) {
            return nullptr;
        }
        return &slots_[entity.index].components;
    }

    [[nodiscard]] EntityComponents& at(EntityHandle entity) {
        EntityComponents* found = find(entity);
        if (found == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live entity"};
        }
        return *found;
    }

    [[nodiscard]] const EntityComponents& at(EntityHandle entity) const {
        const EntityComponents* found = find(entity);
        if (found == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live entity"};
        }
        return *found;
    }

  private:
    struct Slot {
        std::uint32_t generation{};
        EntityComponents components;
    };

    [[nodiscard]] bool live(EntityHandle entity) const noexcept {
        return entity.valid() && entity.index < slots_.size() &&
               slots_[entity.index].generation == entity.generation;
    }

    std::vector<Slot> slots_;
};

} // namespace voxel
