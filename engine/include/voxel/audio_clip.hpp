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

/** @brief Encoded audio file format. */
enum class AudioFormat : std::uint8_t { Unknown, Wav, Flac, Mp3 };

/**
 * @brief Returns the serialized key for an audio format.
 * @param format Audio format.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view audio_format_key(AudioFormat format) noexcept;
/**
 * @brief Determines the format from a file extension.
 * @param path File path.
 * @return Matching format, or unknown.
 */
[[nodiscard]] AudioFormat audio_format_of(const std::filesystem::path& path);
/**
 * @brief Tells whether a path has a supported audio extension.
 * @param path File path.
 * @return True when supported.
 */
[[nodiscard]] bool is_audio_extension(const std::filesystem::path& path);
/**
 * @brief Returns the supported audio file extensions.
 * @return View of the extensions.
 */
[[nodiscard]] std::span<const std::string_view> audio_extensions() noexcept;

/** @brief Format, size and stream policy of a clip. */
struct AudioClipInfo {
    AudioFormat format{AudioFormat::Unknown};
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t channels{1};
    AudioFrames frames{};
    AudioStreamPolicy policy{AudioStreamPolicy::Decompressed};

    /**
     * @brief Returns the clip duration.
     * @return Duration in seconds.
     */
    [[nodiscard]] double duration_seconds() const noexcept;
    /**
     * @brief Returns the size of the decoded samples.
     * @return Size in bytes.
     */
    [[nodiscard]] std::size_t byte_size() const noexcept;
    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AudioClipInfo&) const noexcept = default;
};

/** @brief A decoded audio clip of interleaved float samples. */
class AudioClip final {
  public:
    /** @brief Creates an empty clip. */
    AudioClip() = default;
    /**
     * @brief Creates a clip from decoded samples.
     * @param info Clip information.
     * @param samples Interleaved samples.
     */
    AudioClip(AudioClipInfo info, std::vector<float> samples);

    /**
     * @brief Returns the clip information.
     * @return The information.
     */
    [[nodiscard]] const AudioClipInfo& info() const noexcept {
        return info_;
    }
    /**
     * @brief Returns the interleaved samples.
     * @return View of the samples.
     */
    [[nodiscard]] std::span<const float> samples() const noexcept {
        return samples_;
    }
    /**
     * @brief Returns the length in frames.
     * @return Frame count.
     */
    [[nodiscard]] AudioFrames frames() const noexcept {
        return info_.frames;
    }
    /**
     * @brief Returns the channel count.
     * @return Channels.
     */
    [[nodiscard]] std::uint32_t channels() const noexcept {
        return info_.channels;
    }
    /**
     * @brief Returns the sample rate.
     * @return Sample rate in hertz.
     */
    [[nodiscard]] std::uint32_t sample_rate() const noexcept {
        return info_.sample_rate;
    }
    /**
     * @brief Tells whether the clip holds no samples.
     * @return True when empty.
     */
    [[nodiscard]] bool empty() const noexcept {
        return samples_.empty();
    }

    /**
     * @brief Reads one sample.
     * @param frame Frame index.
     * @param channel Channel index.
     * @return Sample value, zero when out of range.
     */
    [[nodiscard]] float sample(std::int64_t frame,
                               std::uint32_t channel) const noexcept;

  private:
    AudioClipInfo info_{};
    std::vector<float> samples_;
};

/**
 * @brief Decodes encoded audio bytes.
 * @param bytes Encoded file contents.
 * @param format Encoding of the bytes.
 * @return The decoded clip.
 */
[[nodiscard]] AudioClip decode_audio(std::span<const std::byte> bytes,
                                     AudioFormat format);
/**
 * @brief Loads and decodes an audio file.
 * @param path File path.
 * @return The decoded clip.
 */
[[nodiscard]] AudioClip load_audio_clip(const std::filesystem::path& path);
/**
 * @brief Reads clip information without decoding the samples.
 * @param path File path.
 * @return The clip information.
 */
[[nodiscard]] AudioClipInfo
read_audio_clip_info(const std::filesystem::path& path);

/**
 * @brief Resolves an automatic stream policy from clip size and duration.
 * @param requested Requested policy.
 * @param info Clip information.
 * @return Decompressed or stream.
 */
[[nodiscard]] AudioStreamPolicy
resolved_stream_policy(AudioStreamPolicy requested, const AudioClipInfo& info);

/**
 * @brief Tells whether the build can decode a format.
 * @param format Audio format.
 * @return True when decodable.
 */
[[nodiscard]] bool audio_decoding_available(AudioFormat format) noexcept;

/** @brief Parameters of a generated sine tone. */
struct AudioTone {
    float frequency_hz{440.0F};
    double seconds{1.0};
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t channels{1};
};

/**
 * @brief Generates a sine tone clip.
 * @param tone Tone parameters.
 * @return The generated clip.
 */
[[nodiscard]] AudioClip make_audio_tone(const AudioTone& tone);

inline constexpr double audio_stream_threshold_seconds = 12.0;
inline constexpr std::size_t audio_stream_threshold_bytes = 2u << 20u;

} // namespace voxel
