#pragma once

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <span>
#include <vector>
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

/**
 * @brief Opens a file for streaming.
 * @param path Audio file path.
 * @return The stream.
 * @throws std::runtime_error When the format is unsupported, unavailable in
 * this build, or the file is invalid.
 */
[[nodiscard]] std::unique_ptr<AudioStream>
open_audio_stream(const std::filesystem::path& path);

/**
 * One stereo frame.
 */
struct StereoSample {
    float left{};
    float right{};
};

/**
 * Channel count and frame capacity of a StreamRing.
 */
struct StreamShape {
    std::uint32_t channels{1};
    std::size_t frames{};
};

/**
 * Lock-free single-producer single-consumer ring of decoded frames.
 */
class StreamRing final {
  public:
    /**
     * @brief Allocates and clears the ring.
     * @param shape Channels (0 becomes 1) and frame capacity.
     */
    void configure(const StreamShape& shape);
    /**
     * @brief Empties the ring and clears the exhausted flag.
     */
    void reset() noexcept;

    /**
     * @brief Frames the producer can write now.
     * @return The free frame count.
     */
    [[nodiscard]] std::size_t writable_frames() const noexcept;
    /**
     * @brief Frames the consumer can read now.
     * @return The buffered frame count.
     */
    [[nodiscard]] std::size_t readable_frames() const noexcept;
    /**
     * @brief Appends interleaved frames; the caller must not exceed
     * writable_frames.
     * @param interleaved Samples to copy in.
     */
    void write(std::span<const float> interleaved) noexcept;
    /**
     * @brief Pops one frame, duplicating a mono channel to both sides.
     * @param out Receives the frame.
     * @return False when the ring is empty.
     */
    [[nodiscard]] bool read_frame(StereoSample& out) noexcept;

    /**
     * @brief Flags that the source has no more data.
     * @param exhausted New flag value.
     */
    void set_exhausted(bool exhausted) noexcept {
        exhausted_.store(exhausted, std::memory_order_release);
    }
    /**
     * @brief Whether the source has no more data.
     * @return The flag.
     */
    [[nodiscard]] bool exhausted() const noexcept {
        return exhausted_.load(std::memory_order_acquire);
    }
    /**
     * @brief Channels per frame.
     * @return The channel count.
     */
    [[nodiscard]] std::uint32_t channels() const noexcept {
        return channels_;
    }
    /**
     * @brief Internal slot count, one more than the frame capacity.
     * @return The capacity.
     */
    [[nodiscard]] std::size_t capacity() const noexcept {
        return capacity_;
    }
    /**
     * @brief Reads that found the ring empty while data was expected.
     * @return The underrun count.
     */
    [[nodiscard]] std::uint64_t underruns() const noexcept {
        return underruns_.load(std::memory_order_relaxed);
    }
    /**
     * @brief Records one underrun.
     */
    void count_underrun() noexcept {
        underruns_.fetch_add(1, std::memory_order_relaxed);
    }

  private:
    std::vector<float> data_;
    std::size_t capacity_{};
    std::uint32_t channels_{1};
    std::atomic<std::size_t> head_{};
    std::atomic<std::size_t> tail_{};
    std::atomic<bool> exhausted_{};
    std::atomic<std::uint64_t> underruns_{};
};

} // namespace voxel
