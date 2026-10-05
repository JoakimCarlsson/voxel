#include "audio/audio_bridge.hpp"
#include "audio/audio_decode.hpp"
#include "audio/audio_stream.hpp"

#include <algorithm>
#include <stdexcept>
#include <string>
#include <vector>

namespace voxel::audio_driver {
namespace {

constexpr std::size_t message_capacity = 256;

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
 * @brief Reads the message Rust wrote.
 * @param message Buffer Rust wrote its description into.
 * @param storage The text behind the buffer.
 * @return The message text.
 */
[[nodiscard]] std::string message_text(const VoxelAudioBuffer& message,
                                       std::string storage) {
    storage.resize(std::min(message.length, storage.size()));
    return storage;
}

/** Streaming decoder over a file, run by Rust. */
class RustStream final : public AudioStream {
  public:
    /**
     * @brief Takes ownership of an open Rust decoder.
     * @param token Decoder token.
     * @param info Shape of the stream.
     */
    RustStream(std::uint64_t token, const AudioClipInfo& info)
        : token_{token}, info_{info} {}

    /** Closes the decoder. */
    ~RustStream() override {
        voxel_audio_decoder_close(token_);
    }

    /**
     * @brief Reports the stream layout.
     * @return Format, channels, rate and length.
     */
    [[nodiscard]] const AudioClipInfo& info() const noexcept override {
        return info_;
    }

    /**
     * @brief Reads interleaved frames.
     * @param interleaved Destination buffer.
     * @return Frames read, or zero at the end.
     */
    [[nodiscard]] std::size_t read(std::span<float> interleaved) override {
        return voxel_audio_decoder_read(token_, interleaved.data(),
                                        interleaved.size());
    }

    /**
     * @brief Moves the read position.
     * @param frame Target frame; negative values clamp to zero.
     */
    void seek(std::int64_t frame) override {
        voxel_audio_decoder_seek(token_, frame);
    }

  private:
    std::uint64_t token_;
    AudioClipInfo info_;
};

} // namespace

std::unique_ptr<AudioStream> open_stream(const std::filesystem::path& path,
                                         AudioFormat format) {
    const std::u8string text = path.u8string();
    std::string storage(message_capacity, '\0');
    VoxelAudioBuffer message{reinterpret_cast<std::uint8_t*>(storage.data()),
                             storage.size(), 0};
    VoxelAudioClipInfo info{};
    const std::uint64_t token = voxel_audio_decoder_open(
        reinterpret_cast<const std::uint8_t*>(text.data()), text.size(),
        static_cast<std::uint32_t>(format), &info, &message);
    if (token == 0) {
        return nullptr;
    }
    return std::make_unique<RustStream>(token, from_bridge(info));
}

bool can_decode(AudioFormat format) noexcept {
    return format != AudioFormat::Unknown;
}

AudioClip decode(std::span<const std::byte> bytes, AudioFormat format) {
    std::string storage(message_capacity, '\0');
    VoxelAudioBuffer message{reinterpret_cast<std::uint8_t*>(storage.data()),
                             storage.size(), 0};
    VoxelAudioClipInfo info{};
    const std::uint64_t token = voxel_audio_decode(
        reinterpret_cast<const std::uint8_t*>(bytes.data()), bytes.size(),
        static_cast<std::uint32_t>(format), &info, &message);
    if (token == 0) {
        throw std::runtime_error{
            "the " + std::string{audio_format_key(format)} +
            " stream could not be decoded: " + message_text(message, storage)};
    }
    std::vector<float> samples(static_cast<std::size_t>(info.frames) *
                               info.channels);
    const std::size_t held =
        voxel_audio_decoded_take(token, samples.data(), samples.size());
    samples.resize(std::min(held, samples.size()));
    return AudioClip{from_bridge(info), std::move(samples)};
}

} // namespace voxel::audio_driver
