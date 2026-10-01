#include "audio/audio_decode.hpp"
#include "audio/audio_stream.hpp"
#include "drivers/audio/miniaudio/miniaudio_include.hpp"

#include <stdexcept>
#include <string>
#include <vector>

namespace voxel::audio_driver {
namespace {

/** Streaming decoder over a file. */
class MiniaudioStream final : public AudioStream {
  public:
    /** Creates a closed stream. */
    MiniaudioStream() = default;

    /** Releases the decoder when open. */
    ~MiniaudioStream() override {
        if (open_) {
            ma_decoder_uninit(&decoder_);
        }
    }

    /**
     * @brief Opens a file for decoding as float samples.
     * @param path File to open.
     * @param format Format recorded in the stream info.
     * @return True on success.
     */
    [[nodiscard]] bool open(const std::filesystem::path& path,
                            AudioFormat format) {
        ma_decoder_config config = ma_decoder_config_init(ma_format_f32, 0, 0);
        if (ma_decoder_init_file(path.string().c_str(), &config, &decoder_) !=
            MA_SUCCESS) {
            return false;
        }
        open_ = true;
        ma_uint64 frames = 0;
        static_cast<void>(
            ma_decoder_get_length_in_pcm_frames(&decoder_, &frames));
        info_.format = format;
        info_.channels = decoder_.outputChannels;
        info_.sample_rate = decoder_.outputSampleRate;
        info_.frames = AudioFrames{static_cast<std::int64_t>(frames)};
        info_.policy = AudioStreamPolicy::Automatic;
        return true;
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
     * @return Frames read, or zero on error or when closed.
     */
    [[nodiscard]] std::size_t read(std::span<float> interleaved) override {
        if (!open_ || info_.channels == 0) {
            return 0;
        }
        ma_uint64 read = 0;
        const ma_uint64 wanted = interleaved.size() / info_.channels;
        if (wanted == 0 ||
            ma_decoder_read_pcm_frames(&decoder_, interleaved.data(), wanted,
                                       &read) != MA_SUCCESS) {
            return 0;
        }
        return static_cast<std::size_t>(read);
    }

    /**
     * @brief Moves the read position.
     * @param frame Target frame; negative values clamp to zero.
     */
    void seek(std::int64_t frame) override {
        if (open_) {
            static_cast<void>(ma_decoder_seek_to_pcm_frame(
                &decoder_, static_cast<ma_uint64>(frame < 0 ? 0 : frame)));
        }
    }

  private:
    ma_decoder decoder_{};
    AudioClipInfo info_{};
    bool open_{};
};

} // namespace

std::unique_ptr<AudioStream> open_stream(const std::filesystem::path& path,
                                         AudioFormat format) {
    auto stream = std::make_unique<MiniaudioStream>();
    if (!stream->open(path, format)) {
        return nullptr;
    }
    return stream;
}

bool can_decode(AudioFormat format) noexcept {
    return format != AudioFormat::Unknown;
}

AudioClip decode(std::span<const std::byte> bytes, AudioFormat format) {
    ma_decoder_config config = ma_decoder_config_init(ma_format_f32, 0, 0);
    ma_decoder decoder{};
    if (ma_decoder_init_memory(bytes.data(), bytes.size(), &config, &decoder) !=
        MA_SUCCESS) {
        throw std::runtime_error{"the " +
                                 std::string{audio_format_key(format)} +
                                 " stream could not be decoded"};
    }
    ma_uint64 frames = 0;
    if (ma_decoder_get_length_in_pcm_frames(&decoder, &frames) != MA_SUCCESS) {
        ma_decoder_uninit(&decoder);
        throw std::runtime_error{"the audio stream has no readable length"};
    }
    const std::uint32_t channels = decoder.outputChannels;
    std::vector<float> samples(static_cast<std::size_t>(frames) * channels);
    ma_uint64 read = 0;
    if (frames > 0 && ma_decoder_read_pcm_frames(&decoder, samples.data(),
                                                 frames, &read) != MA_SUCCESS) {
        ma_decoder_uninit(&decoder);
        throw std::runtime_error{"the audio stream could not be read"};
    }
    AudioClipInfo info;
    info.format = format;
    info.sample_rate = decoder.outputSampleRate;
    info.channels = channels;
    info.frames = AudioFrames{static_cast<std::int64_t>(read)};
    info.policy = AudioStreamPolicy::Decompressed;
    ma_decoder_uninit(&decoder);
    samples.resize(static_cast<std::size_t>(read) * channels);
    return AudioClip{info, std::move(samples)};
}

} // namespace voxel::audio_driver
