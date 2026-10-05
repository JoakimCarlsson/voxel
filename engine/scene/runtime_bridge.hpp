#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust behaviour runtime. A runtime is named by a nonzero
 * token and lives in Rust; C++ owns the behaviours and names each by the id
 * Rust issued. Every pointer argument is to memory C++ owns, read or written
 * during the call and never kept. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/runtime.rs`.
 */
extern "C" {

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelRuntimeHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** A behaviour to add. */
struct VoxelRuntimeEntry {
    VoxelRuntimeHandle entity;
    std::uint64_t component_high;
    std::uint64_t component_low;
    const char* kind;
    std::size_t kind_length;
    std::uint32_t enabled;
    std::uint32_t reserved;
};

/** A caller-owned byte buffer Rust writes into; mirrors `Buffer`. */
struct VoxelRuntimeBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

static_assert(sizeof(VoxelRuntimeHandle) == 8);
static_assert(sizeof(VoxelRuntimeEntry) == 48);

/** @brief Creates a runtime; returns its token, zero on failure. */
std::uint64_t voxel_runtime_create();
/** @brief Destroys a runtime. */
void voxel_runtime_destroy(std::uint64_t runtime);
/** @brief Adds a batch of behaviours and writes their ids in entry order. */
void voxel_runtime_add(std::uint64_t runtime, const VoxelRuntimeEntry* entries,
                       std::size_t count, std::uint64_t* ids);
/** @brief Marks every behaviour from an id onward initialized. */
void voxel_runtime_initialize_from(std::uint64_t runtime, std::uint64_t first);
/** @brief Sets whether a behaviour asks to be enabled. */
void voxel_runtime_set_enabled(std::uint64_t runtime, std::uint64_t id,
                               std::uint32_t enabled);
/**
 * @brief Finds the next behaviour whose activity must change, from the
 * position the cursor holds, and records the change.
 * @return Nonzero when one was found.
 */
std::uint32_t voxel_runtime_next_activation(std::uint64_t runtime,
                                            std::uint64_t world,
                                            std::size_t* cursor,
                                            std::uint64_t* id,
                                            std::uint32_t* active);
/** @brief Writes the initialized, active behaviours in execution order;
 * returns the full count. */
std::size_t voxel_runtime_runnable(std::uint64_t runtime, std::uint64_t* output,
                                   std::size_t capacity);
/** @brief Subscribes a behaviour: 0 contacts, 1 destruction, 2 animation. */
void voxel_runtime_subscribe(std::uint64_t runtime, std::uint32_t channel,
                             std::uint64_t id);
/** @brief Writes the active subscribers of a channel; returns the full count.
 */
std::size_t voxel_runtime_listening(std::uint64_t runtime,
                                    std::uint32_t channel,
                                    std::uint64_t* output,
                                    std::size_t capacity);
/** @brief Removes a behaviour from every list of subscribers. */
void voxel_runtime_forget(std::uint64_t runtime, std::uint64_t id);
/** @brief Removes a behaviour and its subscriptions. */
void voxel_runtime_release(std::uint64_t runtime, std::uint64_t id);
/** @brief Removes every behaviour and subscription. */
void voxel_runtime_clear(std::uint64_t runtime);
/** @brief Writes the behaviours dying with the entities queued for
 * destruction, latest first; returns the full count. */
std::size_t voxel_runtime_doomed(std::uint64_t runtime, std::uint64_t world,
                                 std::uint64_t* output, std::size_t capacity);
/** @brief Finds the behaviour implementing a component; zero when none. */
std::uint64_t voxel_runtime_find_component(std::uint64_t runtime,
                                           std::uint64_t high,
                                           std::uint64_t low);
/** @brief Writes the behaviours of a type on an entity; returns the full
 * count. */
std::size_t voxel_runtime_find(std::uint64_t runtime, VoxelRuntimeHandle entity,
                               const char* kind, std::size_t kind_length,
                               std::uint64_t* output, std::size_t capacity);
/** @brief Queues a spawn request; returns its token. */
std::uint64_t voxel_runtime_spawn(std::uint64_t runtime);
/** @brief How many tokens wait for the structural boundary. */
std::size_t voxel_runtime_pending_spawns(std::uint64_t runtime);
/** @brief Takes the waiting tokens, oldest first; returns how many there were.
 */
std::size_t voxel_runtime_take_spawns(std::uint64_t runtime,
                                      std::uint64_t* output,
                                      std::size_t capacity);
/** @brief Records what became of a request: state 1 succeeded, 2 failed. */
void voxel_runtime_resolve_spawn(std::uint64_t runtime, std::uint64_t token,
                                 std::uint32_t state, VoxelRuntimeHandle root,
                                 const char* message,
                                 std::size_t message_length);
/** @brief Reads what became of a request: state 0 pending, 1 succeeded, 2
 * failed. */
void voxel_runtime_spawn_result(std::uint64_t runtime, std::uint64_t token,
                                std::uint32_t* state, VoxelRuntimeHandle* root,
                                VoxelRuntimeBuffer* message);
/** @brief Forgets the spawn requests and results. */
void voxel_runtime_clear_spawns(std::uint64_t runtime);
/** @brief Sets a flag: 0 loaded, 1 animating, 2 playing particles. */
void voxel_runtime_set_flag(std::uint64_t runtime, std::uint32_t flag,
                            std::uint32_t value);
/** @brief Reads a flag: 0 loaded, 1 animating, 2 playing particles. */
std::uint32_t voxel_runtime_flag(std::uint64_t runtime, std::uint32_t flag);

} // extern "C"
