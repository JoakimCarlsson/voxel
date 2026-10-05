#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust asset cache bookkeeping, asset reference
 * resolution and PNG encoder. The C++ side owns every byte and every loaded
 * asset: it allocates the inputs and the buffers, and nothing is allocated by
 * Rust for C++ to free.
 */
extern "C" {

/**
 * A caller-owned byte buffer that Rust writes into. Mirrors `Buffer` in
 * `engine/rust/voxel_native/src/ffi/buffer.rs`.
 */
struct VoxelAssetBuffer {
    /** First byte; may be null when capacity is zero. */
    std::uint8_t* data;
    /** Bytes Rust may write. */
    std::size_t capacity;
    /** Set by Rust to the full number of bytes the content needs. */
    std::size_t length;
};

/**
 * Outcomes of the asset calls. Mirror `Status` in the Rust crate
 * (`ffi/status.rs`).
 */
inline constexpr std::int32_t voxel_asset_ok = 0;
inline constexpr std::int32_t voxel_asset_buffer_too_small = 1;
inline constexpr std::int32_t voxel_asset_invalid_argument = 3;
inline constexpr std::int32_t voxel_asset_missing = 6;

/** Number of asset kinds a cache tracks; mirrors `AssetKind::COUNT`. */
inline constexpr std::size_t voxel_asset_kind_count = 7;
/** The slot entry `voxel_asset_cache_forget` writes for a kind that held
 * nothing. */
inline constexpr std::uint32_t voxel_asset_no_slot = 0xFFFFFFFFU;

/** @brief Creates an empty asset cache and returns its token. */
std::uint64_t voxel_asset_cache_create();
/** @brief Drops an asset cache. */
void voxel_asset_cache_close(std::uint64_t cache);
/**
 * @brief Looks up the slot holding the asset of a kind at a path.
 * @param cache Cache token.
 * @param kind Kind code; mirrors `AssetKind` in `cache.rs`.
 * @param path Asset path, normalised by Rust.
 * @param length Size of path.
 * @param key Receives the normalised path; it never needs more than length
 * bytes.
 * @param slot Receives the slot on voxel_asset_ok.
 * @param message Receives a UTF-8 description on voxel_asset_invalid_argument.
 * @return voxel_asset_ok on a hit, voxel_asset_missing when not cached, or a
 * failure status.
 */
std::int32_t voxel_asset_cache_find(std::uint64_t cache, std::uint32_t kind,
                                    const std::uint8_t* path,
                                    std::size_t length, VoxelAssetBuffer* key,
                                    std::uint32_t* slot,
                                    VoxelAssetBuffer* message);
/**
 * @brief Gives the asset of a kind at a path a slot, the one it holds or a new
 * one.
 * @return voxel_asset_ok with the slot, or a failure status; the arguments are
 * those of voxel_asset_cache_find.
 */
std::int32_t voxel_asset_cache_claim(std::uint64_t cache, std::uint32_t kind,
                                     const std::uint8_t* path,
                                     std::size_t length, VoxelAssetBuffer* key,
                                     std::uint32_t* slot,
                                     VoxelAssetBuffer* message);
/**
 * @brief Drops the assets of every kind at a path; a path that cannot be a key
 * is ignored.
 * @param slots Receives voxel_asset_kind_count entries: the slot freed per
 * kind, or voxel_asset_no_slot.
 */
void voxel_asset_cache_forget(std::uint64_t cache, const std::uint8_t* path,
                              std::size_t length, std::uint32_t* slots);
/** @brief Drops every cached asset and every pending load. */
void voxel_asset_cache_clear(std::uint64_t cache);
/**
 * @brief Marks a prefab key as loading.
 * @return 1 when it was not loading, 0 when it already was.
 */
std::int32_t voxel_asset_cache_begin_load(std::uint64_t cache,
                                          const std::uint8_t* key,
                                          std::size_t length);
/** @brief Marks a prefab key as no longer loading. */
void voxel_asset_cache_end_load(std::uint64_t cache, const std::uint8_t* key,
                                std::size_t length);
/**
 * @brief Resolves an asset reference to the path the index found for it.
 * @param high Upper half of the identifier.
 * @param low Lower half of the identifier.
 * @param last_known Path the reference was last seen at; may be empty.
 * @param last_known_length Size of last_known.
 * @param found The index's path for the identifier; empty when none.
 * @param found_length Size of found.
 * @param output Receives the path; on voxel_asset_buffer_too_small its length
 * is the bytes needed.
 * @param message Receives a UTF-8 description when the reference cannot be
 * resolved.
 * @return voxel_asset_ok, voxel_asset_buffer_too_small or a failure status.
 */
std::int32_t voxel_asset_resolve(std::uint64_t high, std::uint64_t low,
                                 const std::uint8_t* last_known,
                                 std::size_t last_known_length,
                                 const std::uint8_t* found,
                                 std::size_t found_length,
                                 VoxelAssetBuffer* output,
                                 VoxelAssetBuffer* message);
/**
 * @brief Encodes RGBA8 pixels as a PNG file.
 * @param width Image width.
 * @param height Image height.
 * @param pixels Pixel bytes; may be null when length is zero.
 * @param length Size of pixels.
 * @param output Receives the file; on voxel_asset_buffer_too_small its length
 * is the bytes needed.
 * @param message Receives a UTF-8 description on failure.
 * @return voxel_asset_ok, voxel_asset_buffer_too_small,
 * voxel_asset_invalid_argument for an empty or short image, or a failure
 * status.
 */
std::int32_t voxel_png_encode(std::uint32_t width, std::uint32_t height,
                              const std::uint8_t* pixels, std::size_t length,
                              VoxelAssetBuffer* output,
                              VoxelAssetBuffer* message);

} // extern "C"
