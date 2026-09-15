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

class AudioStream {
  public:
    AudioStream() = default;
    virtual ~AudioStream() = default;

    AudioStream(const AudioStream&) = delete;
    AudioStream& operator=(const AudioStream&) = delete;

    [[nodiscard]] virtual const AudioClipInfo& info() const noexcept = 0;
    [[nodiscard]] virtual std::size_t read(std::span<float> interleaved) = 0;
    virtual void seek(std::int64_t frame) = 0;
};

[[nodiscard]] std::unique_ptr<AudioStream>
open_audio_stream(const std::filesystem::path& path);

struct StereoSample {
    float left{};
    float right{};
};

struct StreamShape {
    std::uint32_t channels{1};
    std::size_t frames{};
};

class StreamRing final {
  public:
    void configure(const StreamShape& shape);
    void reset() noexcept;

    [[nodiscard]] std::size_t writable_frames() const noexcept;
    [[nodiscard]] std::size_t readable_frames() const noexcept;
    void write(std::span<const float> interleaved) noexcept;
    [[nodiscard]] bool read_frame(StereoSample& out) noexcept;

    void set_exhausted(bool exhausted) noexcept {
        exhausted_.store(exhausted, std::memory_order_release);
    }
    [[nodiscard]] bool exhausted() const noexcept {
        return exhausted_.load(std::memory_order_acquire);
    }
    [[nodiscard]] std::uint32_t channels() const noexcept {
        return channels_;
    }
    [[nodiscard]] std::size_t capacity() const noexcept {
        return capacity_;
    }
    [[nodiscard]] std::uint64_t underruns() const noexcept {
        return underruns_.load(std::memory_order_relaxed);
    }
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
