#pragma once

#include <cstddef>
#include <span>
#include <voxel/audio_clip.hpp>

namespace voxel::audio_driver {

[[nodiscard]] bool can_decode(AudioFormat format) noexcept;
[[nodiscard]] AudioClip decode(std::span<const std::byte> bytes,
                               AudioFormat format);

} // namespace voxel::audio_driver
