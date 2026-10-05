#include "assets/file_io.hpp"
#include "audio/audio_bridge.hpp"
#include "audio/audio_decode.hpp"
#include "audio/audio_stream.hpp"

#include <algorithm>
#include <array>
#include <memory>
#include <stdexcept>
#include <string>
#include <voxel/audio_clip.hpp>

namespace voxel {
namespace {

constexpr std::array<std::string_view, 3> extensions{".wav", ".flac", ".mp3"};

/**
 * Bytes reserved for an error description from the Rust audio code.
 */
constexpr std::size_t message_capacity = 256;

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
 * @brief Converts a clip description from the bridge layout.
 * @param info Bridge description.
 * @return The description.
 */
[[nodiscard]] AudioClipInfo
from_bridge(const VoxelAudioClipInfo& info) noexcept {
    AudioClipInfo result;
    result.format = static_cast<AudioFormat>(info.format);
    result.sample_rate = info.sample_rate;
    result.channels = info.channels;
    result.frames = AudioFrames{info.frames};
    result.policy = static_cast<AudioStreamPolicy>(info.policy);
    return result;
}

/**
 * @brief Throws the failure Rust described.
 * @param message Buffer Rust wrote its description into.
 * @param storage The text behind the buffer.
 * @throws std::runtime_error Always.
 */
[[noreturn]] void throw_failure(const VoxelAudioBuffer& message,
                                std::string& storage) {
    storage.resize(std::min(message.length, storage.size()));
    throw std::runtime_error{storage};
}

/**
 * @brief Decodes a whole WAV file in Rust.
 * @param bytes File contents.
 * @return The decoded clip.
 * @throws std::runtime_error When the data is not a usable PCM or float WAV.
 */
[[nodiscard]] AudioClip decode_wav(std::span<const std::byte> bytes) {
    const auto* data = reinterpret_cast<const std::uint8_t*>(bytes.data());
    std::string text(message_capacity, '\0');
    VoxelAudioBuffer message{reinterpret_cast<std::uint8_t*>(text.data()),
                             text.size(), 0};
    VoxelAudioClipInfo info{};
    if (voxel_audio_wav_probe(data, bytes.size(), &info, &message) != 0) {
        throw_failure(message, text);
    }
    std::vector<float> samples(static_cast<std::size_t>(info.frames) *
                               info.channels);
    std::size_t count = 0;
    if (voxel_audio_wav_decode(data, bytes.size(), samples.data(),
                               samples.size(), &count, &info, &message) != 0) {
        throw_failure(message, text);
    }
    samples.resize(std::min(count, samples.size()));
    return AudioClip{from_bridge(info), std::move(samples)};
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
    const AudioFormat format = audio_format_of(path);
    if (format == AudioFormat::Unknown) {
        throw std::runtime_error{"unsupported audio file " +
                                 path.generic_string()};
    }
    if (format == AudioFormat::Wav) {
        const std::u8string text = path.u8string();
        std::string storage(message_capacity, '\0');
        VoxelAudioBuffer message{
            reinterpret_cast<std::uint8_t*>(storage.data()), storage.size(), 0};
        VoxelAudioClipInfo info{};
        if (voxel_audio_wav_stream_info(
                reinterpret_cast<const std::uint8_t*>(text.data()), text.size(),
                &info, &message) != 0) {
            throw_failure(message, storage);
        }
        return from_bridge(info);
    }
    const std::unique_ptr<AudioStream> stream =
        audio_driver::open_stream(path, format);
    if (stream == nullptr) {
        throw std::runtime_error{
            "this build cannot stream " +
            std::string{audio_format_key(format)} +
            ": configure the engine with VOXEL_ENABLE_AUDIO=ON"};
    }
    return stream->info();
}

AudioStreamPolicy resolved_stream_policy(AudioStreamPolicy requested,
                                         const AudioClipInfo& info) {
    VoxelAudioClipInfo raw{};
    raw.format = static_cast<std::uint32_t>(info.format);
    raw.sample_rate = info.sample_rate;
    raw.channels = info.channels;
    raw.frames = info.frames.value;
    raw.policy = static_cast<std::uint32_t>(info.policy);
    return static_cast<AudioStreamPolicy>(voxel_audio_resolved_stream_policy(
        static_cast<std::uint32_t>(requested), &raw));
}

bool audio_decoding_available(AudioFormat format) noexcept {
    if (format == AudioFormat::Wav) {
        return true;
    }
    return audio_driver::can_decode(format);
}

AudioClip make_audio_tone(const AudioTone& tone) {
    VoxelAudioTone request{};
    request.frequency_hz = tone.frequency_hz;
    request.channels = tone.channels;
    request.sample_rate = tone.sample_rate;
    request.seconds = tone.seconds;
    VoxelAudioClipInfo info{};
    std::size_t count = 0;
    voxel_audio_tone(&request, nullptr, 0, &count, &info);
    std::vector<float> samples(count);
    voxel_audio_tone(&request, samples.data(), samples.size(), &count, &info);
    return AudioClip{from_bridge(info), std::move(samples)};
}

} // namespace voxel
