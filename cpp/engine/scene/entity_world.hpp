#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/entity.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** An entity and the global transform to write to its consumers. */
struct ResolvedTransform {
    EntityHandle entity{};
    Transform global{};
};

/** An entity whose activity in the hierarchy changed. */
struct ActivityChange {
    EntityHandle entity{};
    bool active{};
};

/** The work the transform cache did since the last publish. */
struct TransformWork {
    std::uint64_t dirty{};
    std::uint64_t invalidated{};
    std::uint64_t resolved{};
    std::uint64_t synchronized{};
};

/**
 * The entities of a scene: their hierarchy, groups, activity, destroy queue and
 * global transforms. The state lives in the Rust entity world; the entity
 * records, the live list, the group index and the destroy queue are read-only
 * copies refreshed after every call that changes them, so a reference or span
 * handed out stays valid until the next call that changes what it shows.
 */
class EntityWorld final {
  public:
    /** @brief Creates an empty world. */
    EntityWorld();
    ~EntityWorld();

    EntityWorld(EntityWorld&& other) noexcept;
    EntityWorld& operator=(EntityWorld&& other) noexcept;
    EntityWorld(const EntityWorld&) = delete;
    EntityWorld& operator=(const EntityWorld&) = delete;

    /** @return The token naming the world in Rust. */
    [[nodiscard]] std::uint64_t token() const noexcept;

    /**
     * @brief Tests whether a handle names a live entity.
     * @param handle Handle to test.
     * @return True when it does.
     */
    [[nodiscard]] bool contains(EntityHandle handle) const noexcept;
    /**
     * @brief Finds an entity.
     * @param handle Handle of the entity.
     * @return The entity, or nullptr when it is not live.
     */
    [[nodiscard]] Entity* find(EntityHandle handle) noexcept;
    /** @copydoc find(EntityHandle) */
    [[nodiscard]] const Entity* find(EntityHandle handle) const noexcept;
    /**
     * @brief Returns an entity.
     * @param handle Handle of the entity.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] Entity& at(EntityHandle handle);
    /** @copydoc at(EntityHandle) */
    [[nodiscard]] const Entity& at(EntityHandle handle) const;
    /** @brief Returns the live entities in creation order, disturbed by
     * removals. */
    [[nodiscard]] std::span<const EntityHandle> handles() const noexcept;
    /** @brief Returns the entities that have no parent. */
    [[nodiscard]] std::vector<EntityHandle> roots() const;

    /**
     * @brief Creates an entity and settles its activity.
     * @param config Name, transform, parent and activity.
     * @return Handle of the new entity.
     * @throws std::out_of_range If the parent is not live.
     * @throws std::invalid_argument If the name is empty.
     */
    [[nodiscard]] EntityHandle create(EntityConfig config);
    /**
     * @brief Removes an entity whose children and components are already gone.
     * @param handle Entity to remove.
     * @throws std::out_of_range If the handle is not live.
     */
    void remove(EntityHandle handle);
    /**
     * @brief Renames an entity.
     * @param handle Entity to rename.
     * @param name New name.
     * @throws std::out_of_range If the handle is not live.
     * @throws std::invalid_argument If the name is empty.
     */
    void set_name(EntityHandle handle, std::string_view name);
    /**
     * @brief Sets the local transform of an entity and marks its subtree for
     * synchronisation.
     * @param handle Entity to move.
     * @param transform Transform relative to the parent.
     * @throws std::out_of_range If the handle is not live.
     */
    void set_transform(EntityHandle handle, const Transform& transform);
    /**
     * @brief Sets the transform of an entity so that its global transform
     * becomes the given one.
     * @param handle Entity to move.
     * @param global Wanted global transform.
     * @throws std::out_of_range If the handle is not live.
     */
    void set_global_transform(EntityHandle handle, const Transform& global);
    /**
     * @brief Returns the global transform of an entity, resolving stale
     * ancestors on the way.
     * @param handle Entity to resolve.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] Transform global_transform(EntityHandle handle);
    /**
     * @brief Returns the global transform of an entity, or the identity when it
     * is not live.
     * @param handle Entity to resolve.
     */
    [[nodiscard]] Transform resolve_global(EntityHandle handle) const noexcept;
    /**
     * @brief Moves an entity under a parent.
     * @param handle Entity to move.
     * @param parent New parent, invalid for a root.
     * @param keep_global Whether the global transform is kept.
     * @throws std::invalid_argument If the parent is the entity or not live, or
     * the move would make a cycle.
     * @throws std::out_of_range If a handle on the way is not live.
     */
    void reparent(EntityHandle handle, EntityHandle parent, bool keep_global);
    /**
     * @brief Sets whether an entity itself is active.
     * @param handle Entity to change.
     * @param active New state.
     * @throws std::out_of_range If the handle is not live.
     */
    void set_active(EntityHandle handle, bool active);
    /**
     * @brief Adds an entity to a group, creating the group when needed.
     * @param handle Entity to add.
     * @param group Group name.
     * @throws std::invalid_argument If the name is empty.
     * @throws std::out_of_range If the handle is not live.
     */
    void join_group(EntityHandle handle, std::string_view group);
    /**
     * @brief Removes an entity from a group.
     * @param handle Entity to remove.
     * @param group Group name.
     * @throws std::out_of_range If the handle is not live.
     */
    void leave_group(EntityHandle handle, std::string_view group);
    /**
     * @brief Copies the groups and activity of one entity to another.
     * @param source Entity to copy from.
     * @param target Entity that receives the state.
     */
    void inherit_state(EntityHandle source, EntityHandle target);
    /**
     * @brief Finds an entity by a path of names below a root.
     * @param root Entity to start at; invalid starts at the roots.
     * @param path Names separated by slashes.
     * @return The entity, or an invalid handle.
     * @throws std::out_of_range If the root is not live.
     */
    [[nodiscard]] EntityHandle find_path(EntityHandle root,
                                         std::string_view path);
    /**
     * @brief Returns the members of a group sorted by entity index.
     * @param group Group name.
     */
    [[nodiscard]] std::span<const EntityHandle>
    group_entities(std::string_view group) const;
    /** @brief Returns the group names, sorted. */
    [[nodiscard]] std::span<const std::string> group_names() const;

    /**
     * @brief Queues an entity for destruction.
     * @param handle Entity to queue.
     * @return False when it was already queued.
     * @throws std::out_of_range If the handle is not live.
     */
    bool queue_destroy(EntityHandle handle);
    /**
     * @brief Tests whether an entity is queued for destruction.
     * @param handle Entity to test.
     */
    [[nodiscard]] bool is_destroy_queued(EntityHandle handle) const;
    /** @brief Returns the queued entities in the order they were queued. */
    [[nodiscard]] std::span<const EntityHandle> destroy_queue() const;
    /** @brief Empties the destroy queue and returns its entities sorted by
     * index. */
    [[nodiscard]] std::vector<EntityHandle> take_destroy_queue();

    /** @brief Takes the activity changes the calls since the last take
     * caused, in the order they happened. */
    [[nodiscard]] std::vector<ActivityChange> take_activity_changes();

    /**
     * @brief Resolves every dirty subtree in entity index order.
     * @return The transforms to write to the consumers, in the order to write
     * them; valid until the next call that lists transforms.
     */
    [[nodiscard]] std::span<const ResolvedTransform> resolve_transforms();
    /**
     * @brief Lists an entity and its descendants with the global transforms
     * derived from the given one.
     * @param handle Root of the subtree.
     * @param global Global transform of the root.
     * @return The transforms to write; valid until the next call that lists
     * transforms.
     */
    [[nodiscard]] std::span<const ResolvedTransform>
    render_subtree(EntityHandle handle, const Transform& global);
    /**
     * @brief Sets the global transform of an entity as a simulated body moved
     * it and lists its subtree.
     * @param handle Entity the body belongs to.
     * @param global Global transform of the body.
     * @return The transforms to write; valid until the next call that lists
     * transforms.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] std::span<const ResolvedTransform>
    apply_body_pose(EntityHandle handle, const Transform& global);
    /** @brief Takes the transform counters and resets them. */
    [[nodiscard]] TransformWork take_transform_work() const;

  private:
    /** @brief One slot of the entity records. */
    struct Slot {
        std::uint32_t generation{};
        std::optional<Entity> entity;
    };

    /**
     * @brief Raises the exception a failed call stands for.
     * @param status Status the call returned.
     * @throws std::out_of_range or std::invalid_argument.
     */
    [[noreturn]] void raise(std::int32_t status) const;
    /** @brief Checks a status and raises when it is a failure. */
    void check(std::int32_t status) const;
    /**
     * @brief Collects the changes of the latest calls and refreshes what they
     * touched.
     */
    void sync();
    /**
     * @brief Re-reads the record of an entity.
     * @param handle Entity to read.
     */
    void refresh(EntityHandle handle);
    /** @brief Re-reads the group index. */
    void refresh_groups() const;
    /** @brief Re-reads the destroy queue. */
    void refresh_queue() const;
    /**
     * @brief Copies the transforms the latest listing call left.
     * @param count How many there are.
     * @return The copy.
     */
    [[nodiscard]] std::span<const ResolvedTransform>
    read_resolved(std::size_t count);

    std::uint64_t world_{};
    std::vector<Slot> slots_;
    std::vector<EntityHandle> live_;
    std::vector<ActivityChange> changes_;
    std::vector<ResolvedTransform> resolved_;
    std::vector<std::uint8_t> scratch_;
    mutable std::vector<std::string> group_names_;
    mutable std::vector<std::vector<EntityHandle>> group_members_;
    mutable std::vector<EntityHandle> queue_;
    mutable bool groups_stale_{};
    mutable bool queue_stale_{};
    std::uint64_t group_revision_{};
    std::uint64_t queue_revision_{};
};

} // namespace voxel
