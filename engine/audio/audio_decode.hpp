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

[[nodiscard]] bool can_decode(AudioFormat format) noexcept;
[[nodiscard]] AudioClip decode(std::span<const std::byte> bytes,
                               AudioFormat format);
[[nodiscard]] std::unique_ptr<AudioStream>
open_stream(const std::filesystem::path& path, AudioFormat format);

} // namespace voxel::audio_driver
