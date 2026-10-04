#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <voxel/audio_clip.hpp>

namespace voxel {

/**
 * Pull-based decoder of an audio file.
 */
class AudioStream {
  public:
    /**
     * @brief Creates an empty stream base.
     */
    AudioStream() = default;
    /**
     * @brief Destroys the stream.
     */
    virtual ~AudioStream() = default;

    /**
     * @brief Streams are not copyable.
     */
    AudioStream(const AudioStream&) = delete;
    /**
     * @brief Streams are not copy assignable.
     */
    AudioStream& operator=(const AudioStream&) = delete;

    /**
     * @brief Format of the stream.
     * @return Channels, rate, frame count and format.
     */
    [[nodiscard]] virtual const AudioClipInfo& info() const noexcept = 0;
    /**
     * @brief Decodes the next frames.
     * @param interleaved Output buffer; its size over the channel count is the
     * frames wanted.
     * @return Frames written; 0 at the end.
     */
    [[nodiscard]] virtual std::size_t read(std::span<float> interleaved) = 0;
    /**
     * @brief Moves the read position.
     * @param frame Target frame.
     */
    virtual void seek(std::int64_t frame) = 0;
};

} // namespace voxel
