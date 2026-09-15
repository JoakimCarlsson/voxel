#include "tests/check.hpp"

#include <cstdint>
#include <cstring>
#include <string>
#include <vector>
#include <voxel/audio_clip.hpp>

namespace voxel::test {
namespace {

void append(std::vector<std::byte>& bytes, const char* tag) {
    for (std::size_t index = 0; index < 4; ++index) {
        bytes.push_back(static_cast<std::byte>(tag[index]));
    }
}

void append_u32(std::vector<std::byte>& bytes, std::uint32_t value) {
    for (std::size_t index = 0; index < 4; ++index) {
        bytes.push_back(
            static_cast<std::byte>((value >> (8u * index)) & 0xFFu));
    }
}

void append_u16(std::vector<std::byte>& bytes, std::uint16_t value) {
    bytes.push_back(static_cast<std::byte>(value & 0xFFu));
    bytes.push_back(static_cast<std::byte>((value >> 8u) & 0xFFu));
}

[[nodiscard]] std::vector<std::byte>
make_wav(std::uint16_t channels, std::uint32_t rate,
         const std::vector<std::int16_t>& samples) {
    const auto data_size = static_cast<std::uint32_t>(samples.size() * 2);
    std::vector<std::byte> bytes;
    append(bytes, "RIFF");
    append_u32(bytes, 36 + data_size);
    append(bytes, "WAVE");
    append(bytes, "fmt ");
    append_u32(bytes, 16);
    append_u16(bytes, 1);
    append_u16(bytes, channels);
    append_u32(bytes, rate);
    append_u32(bytes, rate * channels * 2);
    append_u16(bytes, static_cast<std::uint16_t>(channels * 2));
    append_u16(bytes, 16);
    append(bytes, "data");
    append_u32(bytes, data_size);
    for (const std::int16_t sample : samples) {
        append_u16(bytes, static_cast<std::uint16_t>(sample));
    }
    return bytes;
}

} // namespace

void test_audio_clip() {
    VOXEL_CHECK(audio_format_of("music/theme.WAV") == AudioFormat::Wav);
    VOXEL_CHECK(audio_format_of("music/theme.flac") == AudioFormat::Flac);
    VOXEL_CHECK(audio_format_of("music/theme.mp3") == AudioFormat::Mp3);
    VOXEL_CHECK(audio_format_of("music/theme.ogg") == AudioFormat::Unknown);
    VOXEL_CHECK(is_audio_extension("a.wav"));
    VOXEL_CHECK(!is_audio_extension("a.scene"));
    VOXEL_CHECK(audio_extensions().size() == 3);
    VOXEL_CHECK(audio_format_key(AudioFormat::Flac) == "flac");
    VOXEL_CHECK(audio_decoding_available(AudioFormat::Wav));

    const std::vector<std::int16_t> samples{0, 16384, -16384, 32767, -32768, 0};
    const AudioClip stereo =
        decode_audio(make_wav(2, 44100, samples), AudioFormat::Wav);
    VOXEL_CHECK(stereo.channels() == 2);
    VOXEL_CHECK(stereo.sample_rate() == 44100);
    VOXEL_CHECK(stereo.frames().value == 3);
    VOXEL_CHECK(approx(stereo.sample(0, 0), 0.0F));
    VOXEL_CHECK(approx(stereo.sample(0, 1), 0.5F, 1e-3F));
    VOXEL_CHECK(approx(stereo.sample(1, 0), -0.5F, 1e-3F));
    VOXEL_CHECK(approx(stereo.sample(2, 0), -1.0F, 1e-3F));
    VOXEL_CHECK(approx(stereo.sample(9, 0), 0.0F));
    VOXEL_CHECK(approx(stereo.sample(0, 7), 0.0F));

    const AudioClip mono =
        decode_audio(make_wav(1, 8000, samples), AudioFormat::Wav);
    VOXEL_CHECK(mono.channels() == 1);
    VOXEL_CHECK(mono.frames().value == 6);
    VOXEL_CHECK(approx(mono.info().duration_seconds(), 6.0 / 8000.0, 1e-6F));
    VOXEL_CHECK(mono.info().byte_size() == 6 * sizeof(float));

    std::vector<std::byte> broken = make_wav(1, 8000, samples);
    broken[0] = static_cast<std::byte>('X');
    VOXEL_CHECK(throws<std::runtime_error>([&broken] {
        static_cast<void>(decode_audio(broken, AudioFormat::Wav));
    }));

    AudioClipInfo brief{};
    brief.sample_rate = 48000;
    brief.channels = 1;
    brief.frames = AudioFrames{48000};
    VOXEL_CHECK(resolved_stream_policy(AudioStreamPolicy::Automatic, brief) ==
                AudioStreamPolicy::Decompressed);
    AudioClipInfo lengthy{};
    lengthy.sample_rate = 48000;
    lengthy.channels = 2;
    lengthy.frames = AudioFrames{std::int64_t{48000} * 60};
    VOXEL_CHECK(resolved_stream_policy(AudioStreamPolicy::Automatic, lengthy) ==
                AudioStreamPolicy::Stream);
    VOXEL_CHECK(
        resolved_stream_policy(AudioStreamPolicy::Decompressed, lengthy) ==
        AudioStreamPolicy::Decompressed);

    const AudioClip tone = make_audio_tone(AudioTone{440.0F, 0.25, 48000, 1});
    VOXEL_CHECK(tone.frames().value == 12000);
    VOXEL_CHECK(tone.channels() == 1);
    VOXEL_CHECK(approx(tone.sample(0, 0), 0.0F));

    VOXEL_CHECK(audio_frames_from_seconds(0.5, 48000).value == 24000);
    VOXEL_CHECK(approx(static_cast<float>(audio_seconds_from_frames(
                           AudioFrames{24000}, 48000)),
                       0.5F));
    VOXEL_CHECK(audio_bus_id("Master") == audio_bus_id("master"));
    VOXEL_CHECK(audio_bus_id("music") != audio_bus_id("effects"));
    VOXEL_CHECK(approx(audio_decibels_to_gain(0.0F), 1.0F));
    VOXEL_CHECK(approx(audio_gain_to_decibels(1.0F), 0.0F));
    VOXEL_CHECK(approx(audio_decibels_to_gain(-6.0F), 0.501F, 1e-3F));
    VOXEL_CHECK(audio_rolloff_from_key("linear") == AudioRolloff::Linear);
    VOXEL_CHECK(audio_rolloff_key(AudioRolloff::None) == "none");
    VOXEL_CHECK(audio_stream_policy_from_key("stream") ==
                AudioStreamPolicy::Stream);
    VOXEL_CHECK(audio_stream_policy_key(AudioStreamPolicy::Automatic) ==
                "automatic");
}

} // namespace voxel::test
