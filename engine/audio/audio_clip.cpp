#include "assets/file_io.hpp"
#include "audio/audio_decode.hpp"
#include "audio/audio_stream.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <numbers>
#include <stdexcept>
#include <string>
#include <voxel/audio_clip.hpp>

namespace voxel {
namespace {

constexpr std::array<std::string_view, 3> extensions{".wav", ".flac", ".mp3"};

/**
 * @brief Lowercases ASCII letters.
 * @param text Text to convert.
 * @return The lowercased copy.
 */
[[nodiscard]] std::string lowered(std::string text) {
    for (char& character : text) {
        if (character >= 'A' && character <= 'Z') {
            character = static_cast<char>(character + ('a' - 'A'));
        }
    }
    return text;
}

/**
 * @brief Reads a little-endian 32-bit value.
 * @param bytes Source bytes.
 * @param offset Byte offset.
 * @return The value.
 * @throws std::runtime_error When the bytes end inside the value.
 */
[[nodiscard]] std::uint32_t read_u32(std::span<const std::byte> bytes,
                                     std::size_t offset) {
    if (offset + 4 > bytes.size()) {
        throw std::runtime_error{"the audio file ends inside a header"};
    }
    std::uint32_t value = 0;
    for (std::size_t index = 0; index < 4; ++index) {
        value |= static_cast<std::uint32_t>(
                     static_cast<unsigned char>(bytes[offset + index]))
                 << (8u * index);
    }
    return value;
}

/**
 * @brief Reads a little-endian 16-bit value.
 * @param bytes Source bytes.
 * @param offset Byte offset.
 * @return The value.
 * @throws std::runtime_error When the bytes end inside the value.
 */
[[nodiscard]] std::uint16_t read_u16(std::span<const std::byte> bytes,
                                     std::size_t offset) {
    if (offset + 2 > bytes.size()) {
        throw std::runtime_error{"the audio file ends inside a header"};
    }
    return static_cast<std::uint16_t>(
        static_cast<unsigned char>(bytes[offset]) |
        (static_cast<unsigned char>(bytes[offset + 1]) << 8u));
}

/**
 * @brief Tests for a chunk tag at an offset.
 * @param bytes Source bytes.
 * @param offset Byte offset.
 * @param tag Expected tag.
 * @return True when the tag matches.
 */
[[nodiscard]] bool tag_is(std::span<const std::byte> bytes, std::size_t offset,
                          std::string_view tag) {
    if (offset + tag.size() > bytes.size()) {
        return false;
    }
    for (std::size_t index = 0; index < tag.size(); ++index) {
        if (static_cast<char>(bytes[offset + index]) != tag[index]) {
            return false;
        }
    }
    return true;
}

/**
 * Byte offset, bit depth and float flag of one PCM sample.
 */
struct PcmField {
    std::size_t offset{};
    std::uint16_t bits{};
    bool floating{};
};

/**
 * @brief Decodes one PCM or float sample to float.
 * @param bytes Source bytes.
 * @param field Sample location and encoding.
 * @return The sample in [-1, 1].
 * @throws std::runtime_error For an unsupported width.
 */
[[nodiscard]] float sample_from_pcm(std::span<const std::byte> bytes,
                                    const PcmField& field) {
    const std::size_t offset = field.offset;
    const std::uint16_t bits_per_sample = field.bits;
    if (field.floating) {
        if (bits_per_sample == 32) {
            float value = 0.0F;
            std::memcpy(&value, bytes.data() + offset, sizeof(value));
            return value;
        }
        double value = 0.0;
        std::memcpy(&value, bytes.data() + offset, sizeof(value));
        return static_cast<float>(value);
    }
    switch (bits_per_sample) {
    case 8:
        return (static_cast<float>(static_cast<unsigned char>(bytes[offset])) -
                128.0F) /
               128.0F;
    case 16: {
        const auto value = static_cast<std::int16_t>(read_u16(bytes, offset));
        return static_cast<float>(value) / 32768.0F;
    }
    case 24: {
        std::int32_t value = static_cast<std::int32_t>(
                                 static_cast<unsigned char>(bytes[offset])) |
                             (static_cast<std::int32_t>(
                                  static_cast<unsigned char>(bytes[offset + 1]))
                              << 8) |
                             (static_cast<std::int32_t>(
                                  static_cast<unsigned char>(bytes[offset + 2]))
                              << 16);
        if ((value & 0x00800000) != 0) {
            value |= static_cast<std::int32_t>(0xFF000000u);
        }
        return static_cast<float>(value) / 8388608.0F;
    }
    case 32: {
        const auto value = static_cast<std::int32_t>(read_u32(bytes, offset));
        return static_cast<float>(value) / 2147483648.0F;
    }
    default:
        break;
    }
    throw std::runtime_error{"unsupported WAV sample width " +
                             std::to_string(bits_per_sample)};
}

/**
 * @brief Decodes a whole WAV file into a clip.
 * @param bytes File contents.
 * @return The decoded clip.
 * @throws std::runtime_error When the data is not a usable PCM or float WAV.
 */
[[nodiscard]] AudioClip decode_wav(std::span<const std::byte> bytes) {
    if (bytes.size() < 12 || !tag_is(bytes, 0, "RIFF") ||
        !tag_is(bytes, 8, "WAVE")) {
        throw std::runtime_error{"the file is not a RIFF/WAVE stream"};
    }
    std::uint16_t format_tag = 0;
    std::uint16_t channels = 0;
    std::uint32_t sample_rate = 0;
    std::uint16_t bits_per_sample = 0;
    std::size_t data_offset = 0;
    std::size_t data_size = 0;
    std::size_t cursor = 12;
    while (cursor + 8 <= bytes.size()) {
        const std::uint32_t size = read_u32(bytes, cursor + 4);
        const std::size_t body = cursor + 8;
        if (tag_is(bytes, cursor, "fmt ")) {
            format_tag = read_u16(bytes, body);
            channels = read_u16(bytes, body + 2);
            sample_rate = read_u32(bytes, body + 4);
            bits_per_sample = read_u16(bytes, body + 14);
            if (format_tag == 0xFFFE && size >= 40) {
                format_tag = read_u16(bytes, body + 24);
            }
        } else if (tag_is(bytes, cursor, "data")) {
            data_offset = body;
            data_size = std::min<std::size_t>(size, bytes.size() - body);
        }
        cursor = body + size + (size % 2);
    }
    if (channels == 0 || sample_rate == 0 || bits_per_sample == 0 ||
        data_size == 0) {
        throw std::runtime_error{"the WAV stream has no usable fmt/data pair"};
    }
    if (format_tag != 1 && format_tag != 3) {
        throw std::runtime_error{"only PCM and IEEE float WAV are supported"};
    }
    const bool floating = format_tag == 3;
    const std::size_t stride = bits_per_sample / 8u;
    const std::size_t total = data_size / stride;
    const std::size_t frames = total / channels;

    std::vector<float> samples(frames * channels);
    for (std::size_t index = 0; index < samples.size(); ++index) {
        samples[index] =
            sample_from_pcm(bytes, PcmField{data_offset + (index * stride),
                                            bits_per_sample, floating});
    }

    AudioClipInfo info;
    info.format = AudioFormat::Wav;
    info.sample_rate = sample_rate;
    info.channels = channels;
    info.frames = AudioFrames{static_cast<std::int64_t>(frames)};
    info.policy = AudioStreamPolicy::Decompressed;
    return AudioClip{info, std::move(samples)};
}

} // namespace

std::string_view audio_format_key(AudioFormat format) noexcept {
    switch (format) {
    case AudioFormat::Wav:
        return "wav";
    case AudioFormat::Flac:
        return "flac";
    case AudioFormat::Mp3:
        return "mp3";
    case AudioFormat::Unknown:
        break;
    }
    return "unknown";
}

AudioFormat audio_format_of(const std::filesystem::path& path) {
    const std::string extension = lowered(path.extension().string());
    if (extension == ".wav") {
        return AudioFormat::Wav;
    }
    if (extension == ".flac") {
        return AudioFormat::Flac;
    }
    if (extension == ".mp3") {
        return AudioFormat::Mp3;
    }
    return AudioFormat::Unknown;
}

bool is_audio_extension(const std::filesystem::path& path) {
    return audio_format_of(path) != AudioFormat::Unknown;
}

std::span<const std::string_view> audio_extensions() noexcept {
    return extensions;
}

double AudioClipInfo::duration_seconds() const noexcept {
    return audio_seconds_from_frames(frames, sample_rate);
}

std::size_t AudioClipInfo::byte_size() const noexcept {
    return static_cast<std::size_t>(frames.value) * channels * sizeof(float);
}

AudioClip::AudioClip(AudioClipInfo info, std::vector<float> samples)
    : info_{info}, samples_{std::move(samples)} {
    if (info_.channels == 0) {
        info_.channels = 1;
    }
    if (info_.sample_rate == 0) {
        info_.sample_rate = audio_default_sample_rate;
    }
    const auto available =
        static_cast<std::int64_t>(samples_.size() / info_.channels);
    if (info_.frames.value <= 0 || info_.frames.value > available) {
        info_.frames = AudioFrames{available};
    }
}

float AudioClip::sample(std::int64_t frame,
                        std::uint32_t channel) const noexcept {
    if (frame < 0 || frame >= info_.frames.value || channel >= info_.channels) {
        return 0.0F;
    }
    const std::size_t index =
        static_cast<std::size_t>(frame) * info_.channels + channel;
    return index < samples_.size() ? samples_[index] : 0.0F;
}

AudioClip decode_audio(std::span<const std::byte> bytes, AudioFormat format) {
    if (format == AudioFormat::Wav) {
        return decode_wav(bytes);
    }
    if (!audio_driver::can_decode(format)) {
        throw std::runtime_error{
            "this build cannot decode " +
            std::string{audio_format_key(format)} +
            ": configure the engine with VOXEL_ENABLE_AUDIO=ON"};
    }
    return audio_driver::decode(bytes, format);
}

AudioClip load_audio_clip(const std::filesystem::path& path) {
    const AudioFormat format = audio_format_of(path);
    if (format == AudioFormat::Unknown) {
        throw std::runtime_error{"unsupported audio file " +
                                 path.generic_string()};
    }
    const std::vector<std::byte> bytes = read_file_bytes(path);
    try {
        return decode_audio(bytes, format);
    } catch (const std::exception& failure) {
        throw std::runtime_error{path.generic_string() + ": " + failure.what()};
    }
}

AudioClipInfo read_audio_clip_info(const std::filesystem::path& path) {
    const std::unique_ptr<AudioStream> stream = open_audio_stream(path);
    return stream->info();
}

AudioStreamPolicy resolved_stream_policy(AudioStreamPolicy requested,
                                         const AudioClipInfo& info) {
    if (requested != AudioStreamPolicy::Automatic) {
        return requested;
    }
    if (info.duration_seconds() >= audio_stream_threshold_seconds ||
        info.byte_size() >= audio_stream_threshold_bytes) {
        return AudioStreamPolicy::Stream;
    }
    return AudioStreamPolicy::Decompressed;
}

bool audio_decoding_available(AudioFormat format) noexcept {
    if (format == AudioFormat::Wav) {
        return true;
    }
    return audio_driver::can_decode(format);
}

AudioClip make_audio_tone(const AudioTone& tone) {
    const std::uint32_t rate =
        tone.sample_rate == 0 ? audio_default_sample_rate : tone.sample_rate;
    const std::uint32_t count = tone.channels == 0 ? 1 : tone.channels;
    const auto frames = static_cast<std::int64_t>(std::max(0.0, tone.seconds) *
                                                  static_cast<double>(rate));
    std::vector<float> samples(static_cast<std::size_t>(frames) * count);
    const double step = 2.0 * std::numbers::pi *
                        static_cast<double>(tone.frequency_hz) /
                        static_cast<double>(rate);
    for (std::int64_t frame = 0; frame < frames; ++frame) {
        const auto value =
            static_cast<float>(std::sin(step * static_cast<double>(frame)));
        for (std::uint32_t channel = 0; channel < count; ++channel) {
            samples[static_cast<std::size_t>(frame) * count + channel] = value;
        }
    }
    AudioClipInfo info;
    info.format = AudioFormat::Wav;
    info.sample_rate = rate;
    info.channels = count;
    info.frames = AudioFrames{frames};
    return AudioClip{info, std::move(samples)};
}

} // namespace voxel
