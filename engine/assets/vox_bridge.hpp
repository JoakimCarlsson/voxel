#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust vox parser. The C++ side owns every byte: it
 * allocates the input and both buffers, and nothing is allocated by Rust for
 * C++ to free. No standard library object, exception or pointer to Rust memory
 * crosses it.
 */
extern "C" {

/**
 * A caller-owned byte buffer that Rust writes into. Mirrors `Buffer` in
 * `engine/rust/voxel_native/src/ffi/buffer.rs`.
 */
struct VoxelVoxBuffer {
    /** First byte; may be null when capacity is zero. */
    std::uint8_t* data;
    /** Bytes Rust may write. */
    std::size_t capacity;
    /** Set by Rust to the full number of bytes the content needs. */
    std::size_t length;
};

/**
 * Outcomes of voxel_vox_parse. Mirror `Status` in the Rust crate
 * (`ffi/status.rs`).
 */
inline constexpr std::int32_t voxel_vox_ok = 0;
inline constexpr std::int32_t voxel_vox_buffer_too_small = 1;
inline constexpr std::int32_t voxel_vox_invalid_argument = 3;
inline constexpr std::int32_t voxel_vox_out_of_range = 4;

/**
 * @brief Parses vox bytes into the flat layout documented in
 * `engine/rust/voxel_native/src/ffi/vox_layout.rs`.
 * @param bytes The whole file; may be null when length is zero.
 * @param length Size of bytes.
 * @param output Receives the encoded model. On voxel_vox_ok its length is the
 * bytes written; on voxel_vox_buffer_too_small it is the bytes needed.
 * @param message Receives a UTF-8 description on any other status, truncated
 * to its capacity; its length is the full size.
 * @return voxel_vox_ok, voxel_vox_buffer_too_small, or a failure status;
 * invalid_argument and out_of_range name those exception classes and every
 * other value stands for std::runtime_error.
 */
std::int32_t voxel_vox_parse(const std::uint8_t* bytes, std::size_t length,
                             VoxelVoxBuffer* output, VoxelVoxBuffer* message);

} // extern "C"
