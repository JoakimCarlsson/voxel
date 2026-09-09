#pragma once

#include <cstdint>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct TransformSlot {
    Transform global{};
    bool stale{true};
    bool pending{};
};

class TransformCache final {
  public:
    void add(EntityHandle entity) {
        if (slots_.size() <= entity.index) {
            slots_.resize(entity.index + 1);
        }
        slots_[entity.index] = Entry{entity.generation, TransformSlot{}};
    }

    void remove(EntityHandle entity) noexcept {
        if (live(entity)) {
            slots_[entity.index] = Entry{};
        }
    }

    [[nodiscard]] TransformSlot* find(EntityHandle entity) noexcept {
        return live(entity) ? &slots_[entity.index].slot : nullptr;
    }

    [[nodiscard]] const TransformSlot*
    find(EntityHandle entity) const noexcept {
        return live(entity) ? &slots_[entity.index].slot : nullptr;
    }

  private:
    struct Entry {
        std::uint32_t generation{};
        TransformSlot slot{};
    };

    [[nodiscard]] bool live(EntityHandle entity) const noexcept {
        return entity.valid() && entity.index < slots_.size() &&
               slots_[entity.index].generation == entity.generation;
    }

    std::vector<Entry> slots_;
};

struct RigidPose {
    Pose previous{};
    Pose current{};
};

class RigidPoseTable final {
  public:
    void record(RigidBodyHandle handle, const Pose& pose) {
        if (!handle.valid()) {
            return;
        }
        if (entries_.size() <= handle.index) {
            entries_.resize(handle.index + 1);
        }
        Entry& entry = entries_[handle.index];
        if (entry.generation != handle.generation || !entry.recorded) {
            entry = Entry{handle.generation, RigidPose{pose, pose}, true};
            return;
        }
        entry.pose.previous = entry.pose.current;
        entry.pose.current = pose;
    }

    void clear(RigidBodyHandle handle) noexcept {
        if (live(handle)) {
            entries_[handle.index] = Entry{};
        }
    }

    [[nodiscard]] const RigidPose* find(RigidBodyHandle handle) const noexcept {
        return live(handle) ? &entries_[handle.index].pose : nullptr;
    }

  private:
    struct Entry {
        std::uint32_t generation{};
        RigidPose pose{};
        bool recorded{};
    };

    [[nodiscard]] bool live(RigidBodyHandle handle) const noexcept {
        return handle.valid() && handle.index < entries_.size() &&
               entries_[handle.index].generation == handle.generation &&
               entries_[handle.index].recorded;
    }

    std::vector<Entry> entries_;
};

} // namespace voxel
