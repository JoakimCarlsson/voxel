#pragma once

#include "assets/vox_bridge.hpp"

#include <cstddef>
#include <cstdint>

namespace voxel {

/*
 * The boundary to the Rust child process. A process is named by a nonzero
 * token, never a pointer; its combined standard output and standard error is
 * collected in Rust and taken in caller-sized chunks. See
 * `engine/rust/voxel_native/src/ffi/window_process.rs`.
 */

/** Statuses of the process calls. */
inline constexpr std::int32_t process_status_ok = 0;
inline constexpr std::int32_t process_status_running = 1;

extern "C" {

/**
 * @brief Launches a process and starts collecting its output.
 * @param arguments Each argument followed by a NUL byte.
 * @param token Receives the process token.
 * @param message Receives the reason on failure.
 * @return Zero on success.
 */
std::int32_t voxel_process_spawn(const std::uint8_t* executable,
                                 std::size_t executable_length,
                                 const std::uint8_t* arguments,
                                 std::size_t arguments_length,
                                 const std::uint8_t* working_directory,
                                 std::size_t working_directory_length,
                                 std::uint64_t* token, VoxelVoxBuffer* message);
/** @brief Kills the process if it is still running, waits for it and forgets
 * it. */
void voxel_process_destroy(std::uint64_t token);
/** @brief Returns the operating system process id, or zero. */
std::uint64_t voxel_process_id(std::uint64_t token);
/** @brief Reads the exit code; returns zero once the process has exited and
 * process_status_running while it runs. */
std::int32_t voxel_process_exit_code(std::uint64_t token, std::int32_t* code);
/** @brief Moves collected output into a buffer and reports the bytes still
 * waiting. */
std::int32_t voxel_process_take_output(std::uint64_t token,
                                       VoxelVoxBuffer* output,
                                       std::size_t* remaining);
/** @brief Blocks until the output stream has been read to its end. */
void voxel_process_drain(std::uint64_t token);
/** @brief Asks the process to terminate, immediately when force is not zero. */
void voxel_process_kill(std::uint64_t token, std::uint32_t force);

} // extern "C"

} // namespace voxel
