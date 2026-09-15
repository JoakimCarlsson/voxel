#include "audio/audio_decode.hpp"
#include "drivers/audio/miniaudio/miniaudio_include.hpp"

#include <stdexcept>
#include <string>
#include <vector>

namespace voxel::audio_driver {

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
