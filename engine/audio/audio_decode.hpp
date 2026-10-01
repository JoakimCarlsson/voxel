#pragma once

#include <cstddef>
#include <filesystem>
#include <memory>
#include <span>
#include <voxel/audio_clip.hpp>

namespace voxel {
class AudioStream;
} // namespace voxel

namespace voxel::audio_driver {

/**
 * @brief Tells whether the build can decode a format.
 * @param format Audio format.
 * @return True when the format is supported.
 */
[[nodiscard]] bool can_decode(AudioFormat format) noexcept;
/**
 * @brief Decodes an encoded audio buffer into float samples.
 * @param bytes Encoded data.
 * @param format Format of the data.
 * @return The decoded clip.
 * @throws std::runtime_error when the data cannot be decoded or this build has
 * no decoder.
 */
[[nodiscard]] AudioClip decode(std::span<const std::byte> bytes,
                               AudioFormat format);
/**
 * @brief Opens a file for streaming decode.
 * @param path File to open.
 * @param format Format of the file.
 * @return The stream, or null when it cannot be opened.
 */
[[nodiscard]] std::unique_ptr<AudioStream>
open_stream(const std::filesystem::path& path, AudioFormat format);

} // namespace voxel::audio_driver
