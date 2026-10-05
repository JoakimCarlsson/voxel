#pragma once

#include "assets/document_bridge.hpp"

#include <cstddef>
#include <cstdint>
#include <vector>
#include <voxel/project.hpp>

extern "C" {

/**
 * A caller-owned byte buffer that Rust writes into. Mirrors `Buffer` in
 * `engine/rust/voxel_native/src/ffi/buffer.rs`.
 */
struct VoxelProjectBuffer {
    /** First byte; may be null when capacity is zero. */
    std::uint8_t* data;
    /** Bytes Rust may write. */
    std::size_t capacity;
    /** Set by Rust to the full number of bytes the content needs. */
    std::size_t length;
};

/** @brief Creates an empty project tree and returns its token. */
std::uint64_t voxel_project_tree_create();
/** @brief Drops a project tree, stopping its watch. */
void voxel_project_tree_close(std::uint64_t tree);
/** @brief Creates an empty asset index and returns its token. */
std::uint64_t voxel_project_index_create();
/** @brief Drops an asset index. */
void voxel_project_index_close(std::uint64_t index);
/**
 * @brief Runs one operation of the Rust project crate.
 * @param op Operation code, one of voxel::ProjectOp.
 * @param handle Token of the tree or index the operation acts on; ignored by
 * the others.
 * @param input Request bytes in the layout of
 * `engine/rust/voxel_native/src/ffi/wire.rs`; may be null when length is zero.
 * @param length Size of input.
 * @param output Receives the answer. On voxel_document_ok its length is the
 * bytes written; on voxel_document_buffer_too_small it is the bytes needed.
 * @param message Receives a UTF-8 description on a failure, truncated to its
 * capacity; its length is the full size.
 * @return voxel_document_ok, voxel_document_buffer_too_small or a failure
 * status.
 */
std::int32_t voxel_project_call(std::uint32_t op, std::uint64_t handle,
                                const std::uint8_t* input, std::size_t length,
                                VoxelProjectBuffer* output,
                                VoxelProjectBuffer* message);

} // extern "C"

namespace voxel {

/** Operation codes of voxel_project_call; mirror `project.rs`. */
enum class ProjectOp : std::uint8_t {
    EntryKind = 0,
    IsAsset = 1,
    IgnoredDirectory = 2,
    IgnoredRelative = 3,
    CreateFolder = 4,
    CreateDocument = 5,
    RemoveEntry = 6,
    LoadProject = 7,
    SaveProject = 8,
    CreateProject = 9,
    EnsureState = 10,
    ProjectPaths = 11,
    BuildSteps = 12,
    Recipes = 13,
    BehaviorSource = 14,
    AddBehavior = 15,
    BehaviorNames = 16,
    TreeSetRoot = 20,
    TreeRescan = 21,
    TreeChanges = 22,
    TreeListing = 23,
    TreeWatching = 24,
    IndexSetRoot = 30,
    IndexScan = 31,
    IndexAdd = 32,
    IndexPathFor = 33,
    IndexIdFor = 34,
    IndexListing = 35,
};

/**
 * @brief Runs an operation of the Rust project crate, growing the answer
 * buffer when the first one is too small.
 * @param op Operation to run.
 * @param handle Token of the tree or index it acts on, zero for none.
 * @param request Request bytes.
 * @return The answer bytes.
 * @throws std::runtime_error With the crate's message when it refuses.
 */
[[nodiscard]] std::vector<std::uint8_t>
project_call(ProjectOp op, std::uint64_t handle, const ByteWriter& request);

/**
 * @brief Runs an operation that acts on no tree or index.
 * @param op Operation to run.
 * @param request Request bytes.
 * @return The answer bytes.
 * @throws std::runtime_error With the crate's message when it refuses.
 */
[[nodiscard]] std::vector<std::uint8_t> project_call(ProjectOp op,
                                                     const ByteWriter& request);

/**
 * @brief Reads an outcome answer: a flag and a message.
 * @param in Answer being read.
 * @return The outcome.
 */
[[nodiscard]] ProjectResult get_outcome(ByteReader& in);

/**
 * @brief Runs an operation whose answer is an outcome.
 * @param op Operation to run.
 * @param request Request bytes.
 * @return The outcome; a refusal of the call is a failed outcome carrying the
 * crate's message.
 */
[[nodiscard]] ProjectResult project_outcome(ProjectOp op,
                                            const ByteWriter& request);

} // namespace voxel
