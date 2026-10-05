#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust entity world. A world is named by a nonzero token
 * and lives in Rust; every pointer argument is to memory C++ owns, read or
 * written during the call and never kept. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/entities.rs`.
 */
extern "C" {

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelEntityHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** A transform as its basis columns and origin; mirrors Transform. */
struct VoxelEntityTransform {
    float basis[3][3];
    float origin[3];
};

/** An entity and the global transform to write to its consumers. */
struct VoxelEntityResolved {
    VoxelEntityHandle entity;
    VoxelEntityTransform global;
};

/** An entity whose activity in the hierarchy changed. */
struct VoxelEntityEffect {
    VoxelEntityHandle entity;
    std::uint32_t active;
};

/** What a collect left to read. */
struct VoxelEntityCollected {
    std::uint32_t effect_count;
    std::uint32_t touched_count;
    std::uint64_t group_revision;
    std::uint64_t queue_revision;
};

/** The work the transform cache did since the last publish. */
struct VoxelEntityStats {
    std::uint64_t dirty;
    std::uint64_t invalidated;
    std::uint64_t resolved;
    std::uint64_t synchronized;
};

/** A caller-owned byte buffer Rust writes into; mirrors `Buffer`. */
struct VoxelEntityBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

static_assert(sizeof(VoxelEntityHandle) == 8);
static_assert(sizeof(VoxelEntityTransform) == 48);
static_assert(sizeof(VoxelEntityResolved) == 56);
static_assert(sizeof(VoxelEntityEffect) == 12);
static_assert(sizeof(VoxelEntityCollected) == 24);
static_assert(sizeof(VoxelEntityStats) == 32);

/** @brief Creates a world; returns its token, zero on failure. */
std::uint64_t voxel_entities_world_create();
/** @brief Destroys a world. */
void voxel_entities_world_destroy(std::uint64_t world);
/**
 * @brief Writes the message of a failure status.
 * @param status Status a call returned.
 * @param message Receives the text, truncated to its capacity.
 */
void voxel_entities_describe(std::int32_t status, VoxelEntityBuffer* message);
/**
 * @brief Creates an entity.
 * @return A status: zero on success, otherwise the exception class in the high
 * byte (1 out_of_range, 2 invalid_argument) and the cause in the low byte.
 */
std::int32_t voxel_entities_create(std::uint64_t world, const char* name,
                                   std::size_t name_length,
                                   const VoxelEntityTransform* transform,
                                   VoxelEntityHandle parent,
                                   std::uint32_t active,
                                   VoxelEntityHandle* created);
/** @brief Removes an entity whose children and components are gone. */
std::int32_t voxel_entities_remove(std::uint64_t world,
                                   VoxelEntityHandle entity);
/** @brief Renames an entity. */
std::int32_t voxel_entities_set_name(std::uint64_t world,
                                     VoxelEntityHandle entity, const char* name,
                                     std::size_t name_length);
/** @brief Sets the local transform of an entity. */
std::int32_t
voxel_entities_set_transform(std::uint64_t world, VoxelEntityHandle entity,
                             const VoxelEntityTransform* transform);
/**
 * @brief Sets the transform so the global transform becomes the given one.
 * @param local Receives the local transform the entity now has.
 */
std::int32_t voxel_entities_set_global_transform(
    std::uint64_t world, VoxelEntityHandle entity,
    const VoxelEntityTransform* global, VoxelEntityTransform* local);
/** @brief Writes the global transform of an entity. */
std::int32_t voxel_entities_global_transform(std::uint64_t world,
                                             VoxelEntityHandle entity,
                                             VoxelEntityTransform* global);
/** @brief Moves an entity under a parent. */
std::int32_t voxel_entities_reparent(std::uint64_t world,
                                     VoxelEntityHandle entity,
                                     VoxelEntityHandle parent,
                                     std::uint32_t keep_global);
/** @brief Sets whether an entity itself is active. */
std::int32_t voxel_entities_set_active(std::uint64_t world,
                                       VoxelEntityHandle entity,
                                       std::uint32_t active);
/** @brief Adds an entity to a group, or removes it when join is zero. */
std::int32_t voxel_entities_set_group(std::uint64_t world,
                                      VoxelEntityHandle entity,
                                      const char* group,
                                      std::size_t group_length,
                                      std::uint32_t join);
/** @brief Copies the groups and activity of one entity to another. */
std::int32_t voxel_entities_inherit_state(std::uint64_t world,
                                          VoxelEntityHandle source,
                                          VoxelEntityHandle target);
/** @brief Finds an entity by a path of names below a root. */
std::int32_t voxel_entities_find(std::uint64_t world, VoxelEntityHandle root,
                                 const char* path, std::size_t path_length,
                                 VoxelEntityHandle* found);
/** @brief Queues an entity for destruction; newly says whether it was new. */
std::int32_t voxel_entities_queue_destroy(std::uint64_t world,
                                          VoxelEntityHandle entity,
                                          std::uint32_t* newly);
/** @brief Empties the destroy queue into the outbox; returns its size. */
std::size_t voxel_entities_take_destroy_queue(std::uint64_t world);
/**
 * @brief Reads a list of handles: 0 the destroy queue, 1 the entities the
 * latest take_destroy_queue returned.
 * @return The full length.
 */
std::size_t voxel_entities_read_handles(std::uint64_t world, std::uint32_t kind,
                                        VoxelEntityHandle* output,
                                        std::size_t capacity);
/** @brief Collects the changes the latest calls caused. */
void voxel_entities_collect(std::uint64_t world, VoxelEntityCollected* result);
/** @brief Reads the activity changes the latest collect found. */
std::size_t voxel_entities_read_effects(std::uint64_t world,
                                        VoxelEntityEffect* output,
                                        std::size_t capacity);
/** @brief Reads the handles of the records the latest collect found changed. */
std::size_t voxel_entities_read_touched(std::uint64_t world,
                                        VoxelEntityHandle* output,
                                        std::size_t capacity);
/**
 * @brief Writes the record of an entity.
 * @return Zero on success, one when the entity is not live, two when the
 * buffer is too small (its length is the size needed).
 */
std::int32_t voxel_entities_read_entity(std::uint64_t world,
                                        VoxelEntityHandle entity,
                                        VoxelEntityBuffer* output);
/** @brief Writes the groups; two when the buffer is too small. */
std::int32_t voxel_entities_read_groups(std::uint64_t world,
                                        VoxelEntityBuffer* output);
/** @brief Resolves every dirty subtree into the outbox; returns its size. */
std::size_t voxel_entities_resolve(std::uint64_t world);
/** @brief Lists a subtree with derived global transforms into the outbox. */
std::size_t voxel_entities_render_subtree(std::uint64_t world,
                                          VoxelEntityHandle entity,
                                          const VoxelEntityTransform* global);
/**
 * @brief Poses an entity as a body moved it.
 * @param local Receives the local transform the entity now has.
 * @return The outbox size, or a negative status.
 */
std::int64_t voxel_entities_apply_body_pose(std::uint64_t world,
                                            VoxelEntityHandle entity,
                                            const VoxelEntityTransform* global,
                                            VoxelEntityTransform* local);
/** @brief Reads the transforms the latest resolving call listed. */
std::size_t voxel_entities_read_resolved(std::uint64_t world,
                                         VoxelEntityResolved* output,
                                         std::size_t capacity);
/** @brief Takes the transform counters and resets them. */
void voxel_entities_publish_stats(std::uint64_t world, VoxelEntityStats* stats);

} // extern "C"
