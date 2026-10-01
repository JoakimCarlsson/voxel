#pragma once

#include <cstdint>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** Cached global transform of one entity with its dirty flags. */
struct TransformSlot {
    Transform global{};
    bool stale{true};
    bool pending{};
};

/** Generation-checked cache of global transforms indexed by entity handle. */
class TransformCache final {
  public:
    /**
     * @brief Creates a stale slot for an entity, replacing any previous one.
     * @param entity Entity to track.
     */
    void add(EntityHandle entity) {
        if (slots_.size() <= entity.index) {
            slots_.resize(entity.index + 1);
        }
        slots_[entity.index] = Entry{entity.generation, TransformSlot{}};
    }

    /**
     * @brief Drops the slot of an entity; stale handles are ignored.
     * @param entity Entity to forget.
     */
    void remove(EntityHandle entity) noexcept {
        if (live(entity)) {
            slots_[entity.index] = Entry{};
        }
    }

    /**
     * @brief Looks up the slot of an entity.
     * @param entity Entity to look up.
     * @return The slot, or nullptr if the handle is not live.
     */
    [[nodiscard]] TransformSlot* find(EntityHandle entity) noexcept {
        return live(entity) ? &slots_[entity.index].slot : nullptr;
    }

    /** @copydoc find(EntityHandle) */
    [[nodiscard]] const TransformSlot*
    find(EntityHandle entity) const noexcept {
        return live(entity) ? &slots_[entity.index].slot : nullptr;
    }

  private:
    /** A slot tagged with the generation of the entity it belongs to. */
    struct Entry {
        std::uint32_t generation{};
        TransformSlot slot{};
    };

    /** @brief Returns whether the handle refers to a tracked entity. */
    [[nodiscard]] bool live(EntityHandle entity) const noexcept {
        return entity.valid() && entity.index < slots_.size() &&
               slots_[entity.index].generation == entity.generation;
    }

    std::vector<Entry> slots_;
};

/** The previous and current pose of a rigid body, for interpolation. */
struct RigidPose {
    Pose previous{};
    Pose current{};
};

/** Generation-checked table of rigid body poses indexed by body handle. */
class RigidPoseTable final {
  public:
    /**
     * @brief Records the latest pose; the first record sets previous equal to
     * current.
     * @param handle Body the pose belongs to; invalid handles are ignored.
     * @param pose Pose after the latest physics step.
     */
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

    /**
     * @brief Forgets the poses of a body.
     * @param handle Body to forget; stale handles are ignored.
     */
    void clear(RigidBodyHandle handle) noexcept {
        if (live(handle)) {
            entries_[handle.index] = Entry{};
        }
    }

    /**
     * @brief Looks up the recorded poses of a body.
     * @param handle Body to look up.
     * @return The poses, or nullptr if none are recorded for the handle.
     */
    [[nodiscard]] const RigidPose* find(RigidBodyHandle handle) const noexcept {
        return live(handle) ? &entries_[handle.index].pose : nullptr;
    }

  private:
    /** A pose pair tagged with the body generation and a recorded flag. */
    struct Entry {
        std::uint32_t generation{};
        RigidPose pose{};
        bool recorded{};
    };

    /** @brief Returns whether the handle has recorded poses. */
    [[nodiscard]] bool live(RigidBodyHandle handle) const noexcept {
        return handle.valid() && handle.index < entries_.size() &&
               entries_[handle.index].generation == handle.generation &&
               entries_[handle.index].recorded;
    }

    std::vector<Entry> entries_;
};

} // namespace voxel
