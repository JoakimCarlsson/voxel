#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/audio.hpp>

namespace voxel {

enum class AudioFormat : std::uint8_t { Unknown, Wav, Flac, Mp3 };

[[nodiscard]] std::string_view audio_format_key(AudioFormat format) noexcept;
[[nodiscard]] AudioFormat audio_format_of(const std::filesystem::path& path);
[[nodiscard]] bool is_audio_extension(const std::filesystem::path& path);
[[nodiscard]] std::span<const std::string_view> audio_extensions() noexcept;

struct AudioClipInfo {
    AudioFormat format{AudioFormat::Unknown};
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t channels{1};
    AudioFrames frames{};
    AudioStreamPolicy policy{AudioStreamPolicy::Decompressed};

    [[nodiscard]] double duration_seconds() const noexcept;
    [[nodiscard]] std::size_t byte_size() const noexcept;
    [[nodiscard]] bool
    operator==(const AudioClipInfo&) const noexcept = default;
};

class AudioClip final {
  public:
    AudioClip() = default;
    AudioClip(AudioClipInfo info, std::vector<float> samples);

    [[nodiscard]] const AudioClipInfo& info() const noexcept {
        return info_;
    }
    [[nodiscard]] std::span<const float> samples() const noexcept {
        return samples_;
    }
    [[nodiscard]] AudioFrames frames() const noexcept {
        return info_.frames;
    }
    [[nodiscard]] std::uint32_t channels() const noexcept {
        return info_.channels;
    }
    [[nodiscard]] std::uint32_t sample_rate() const noexcept {
        return info_.sample_rate;
    }
    [[nodiscard]] bool empty() const noexcept {
        return samples_.empty();
    }

    [[nodiscard]] float sample(std::int64_t frame,
                               std::uint32_t channel) const noexcept;

  private:
    AudioClipInfo info_{};
    std::vector<float> samples_;
};

[[nodiscard]] AudioClip decode_audio(std::span<const std::byte> bytes,
                                     AudioFormat format);
[[nodiscard]] AudioClip load_audio_clip(const std::filesystem::path& path);
[[nodiscard]] AudioClipInfo
read_audio_clip_info(const std::filesystem::path& path);

[[nodiscard]] AudioStreamPolicy
resolved_stream_policy(AudioStreamPolicy requested, const AudioClipInfo& info);

[[nodiscard]] bool audio_decoding_available(AudioFormat format) noexcept;

struct AudioTone {
    float frequency_hz{440.0F};
    double seconds{1.0};
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t channels{1};
};

[[nodiscard]] AudioClip make_audio_tone(const AudioTone& tone);

inline constexpr double audio_stream_threshold_seconds = 12.0;
inline constexpr std::size_t audio_stream_threshold_bytes = 2u << 20u;

} // namespace voxel
