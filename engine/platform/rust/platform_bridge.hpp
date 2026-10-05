#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust platform crate: process memory and directory
 * watching. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/platform.rs`.
 */
extern "C" {

/** A caller-owned byte buffer Rust writes into. */
struct VoxelPlatformBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** @brief Tells whether a relative path is of interest; runs on a Rust thread.
 */
using VoxelDirWatchFilter = std::uint32_t (*)(void* user,
                                              const std::uint8_t* path,
                                              std::size_t length);

/** @brief Bytes of the process in physical memory, or 0. */
std::uint64_t voxel_platform_resident_bytes();
/**
 * @brief Starts watching a directory tree; a token, or zero with message set.
 */
std::uint64_t voxel_dir_watch_start(const std::uint8_t* path,
                                    std::size_t length,
                                    VoxelDirWatchFilter accepts, void* user,
                                    VoxelPlatformBuffer* message);
/** @brief Reports whether a watch is delivering changes. */
std::uint32_t voxel_dir_watch_active(std::uint64_t watch);
/**
 * @brief Writes queued changes into records as a u32 kind, a u32 path length
 * and the path bytes each; the length is zero when nothing is queued.
 */
void voxel_dir_watch_drain(std::uint64_t watch, VoxelPlatformBuffer* records);
/** @brief Stops a watch; no filter call runs after it returns. */
void voxel_dir_watch_close(std::uint64_t watch);

} // extern "C"

static_assert(sizeof(VoxelPlatformBuffer) == 24);
