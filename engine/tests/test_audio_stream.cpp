#include "audio/audio_stream.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <memory>
#include <string>
#include <system_error>
#include <vector>
#include <voxel/audio_world.hpp>

namespace voxel::test {
namespace {

void append_u32(std::string& bytes, std::uint32_t value) {
    for (std::size_t index = 0; index < 4; ++index) {
        bytes.push_back(static_cast<char>((value >> (8u * index)) & 0xFFu));
    }
}

void append_u16(std::string& bytes, std::uint16_t value) {
    bytes.push_back(static_cast<char>(value & 0xFFu));
    bytes.push_back(static_cast<char>((value >> 8u) & 0xFFu));
}

[[nodiscard]] std::filesystem::path
write_wav(const char* name, std::uint32_t frames, std::uint16_t channels) {
    const std::uint32_t data_size = frames * channels * 2;
    std::string bytes;
    bytes += "RIFF";
    append_u32(bytes, 36 + data_size);
    bytes += "WAVE";
    bytes += "fmt ";
    append_u32(bytes, 16);
    append_u16(bytes, 1);
    append_u16(bytes, channels);
    append_u32(bytes, 48000);
    append_u32(bytes, 48000u * channels * 2u);
    append_u16(bytes, static_cast<std::uint16_t>(channels * 2));
    append_u16(bytes, 16);
    bytes += "data";
    append_u32(bytes, data_size);
    for (std::uint32_t frame = 0; frame < frames; ++frame) {
        for (std::uint16_t channel = 0; channel < channels; ++channel) {
            append_u16(bytes, static_cast<std::uint16_t>(
                                  static_cast<std::int16_t>(16384)));
        }
    }

    std::error_code failed;
    const std::filesystem::path directory =
        std::filesystem::temp_directory_path(failed) / "voxel_audio_stream";
    std::filesystem::create_directories(directory, failed);
    const std::filesystem::path path = directory / name;
    std::ofstream file{path, std::ios::binary | std::ios::trunc};
    file.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
    return path;
}

[[nodiscard]] float peak(const std::vector<float>& block) {
    float found = 0.0F;
    for (const float sample : block) {
        found = std::max(found, std::fabs(sample));
    }
    return found;
}

} // namespace

void test_audio_stream() {
    const std::filesystem::path path = write_wav("music.wav", 624000, 1);
    const std::unique_ptr<AudioStream> stream = open_audio_stream(path);
    VOXEL_CHECK(stream->info().channels == 1);
    VOXEL_CHECK(stream->info().sample_rate == 48000);
    VOXEL_CHECK(stream->info().frames.value == 624000);
    VOXEL_CHECK(stream->info().policy == AudioStreamPolicy::Automatic);
    VOXEL_CHECK(
        resolved_stream_policy(AudioStreamPolicy::Automatic, stream->info()) ==
        AudioStreamPolicy::Stream);

    std::vector<float> block(1024, 0.0F);
    VOXEL_CHECK(stream->read(block) == 1024);
    VOXEL_CHECK(approx(block[0], 0.5F, 1e-3F));
    stream->seek(623000);
    VOXEL_CHECK(stream->read(block) == 1000);
    VOXEL_CHECK(stream->read(block) == 0);
    stream->seek(0);
    VOXEL_CHECK(stream->read(block) == 1024);

    const AudioClipInfo header = read_audio_clip_info(path);
    VOXEL_CHECK(header.frames.value == 624000);

    StreamRing ring;
    ring.configure(1, 8);
    VOXEL_CHECK(ring.channels() == 1);
    VOXEL_CHECK(ring.readable_frames() == 0);
    VOXEL_CHECK(ring.writable_frames() == 8);
    const std::vector<float> three{0.25F, 0.5F, 0.75F};
    ring.write(three);
    VOXEL_CHECK(ring.readable_frames() == 3);
    VOXEL_CHECK(ring.writable_frames() == 5);
    float left = 0.0F;
    float right = 0.0F;
    VOXEL_CHECK(ring.read_frame(left, right));
    VOXEL_CHECK(approx(left, 0.25F));
    VOXEL_CHECK(approx(right, 0.25F));
    VOXEL_CHECK(ring.read_frame(left, right));
    VOXEL_CHECK(ring.read_frame(left, right));
    VOXEL_CHECK(!ring.read_frame(left, right));
    VOXEL_CHECK(!ring.exhausted());
    ring.set_exhausted(true);
    VOXEL_CHECK(ring.exhausted());
    ring.reset();
    VOXEL_CHECK(!ring.exhausted());

    AudioWorldConfig config;
    config.backend = AudioBackendKind::Offline;
    config.ramp_seconds = 0.0F;
    config.stream_voices = 1;
    config.stream_buffer_frames = 4096;
    AudioWorld world{config};

    const AudioClipHandle music = world.add_streaming_clip(path);
    VOXEL_CHECK(world.clip_streams(music));
    VOXEL_CHECK(world.clip_info(music).frames.value == 624000);
    VOXEL_CHECK(world.clip_info(music).policy == AudioStreamPolicy::Stream);
    VOXEL_CHECK(world.clip_info(music).duration_seconds() > 12.9);

    const AudioResourceHandle track = world.add_clip_resource(music);
    static_cast<void>(world.create_listener());
    const AudioSourceHandle player = world.create_source();
    world.source(player).set_resource(track);
    world.source(player).set_spatial(false);
    world.source(player).set_bus(world.find_bus(audio_buses::music));
    const AudioPlaybackHandle playing = world.play(player);
    VOXEL_CHECK(playing.valid());

    world.update(0.0F);
    VOXEL_CHECK(!world.status(playing).virtualized);

    std::vector<float> output(std::size_t{2048} * audio_channel_count, 0.0F);
    float loudest = 0.0F;
    for (int index = 0; index < 8; ++index) {
        std::ranges::fill(output, 0.0F);
        VOXEL_CHECK(world.render(output) == 2048);
        loudest = std::max(loudest, peak(output));
        world.update(2048.0F / 48000.0F);
    }
    VOXEL_CHECK(loudest > 0.4F);
    VOXEL_CHECK(world.status(playing).state == AudioPlaybackState::Playing);

    const AudioSourceHandle second = world.create_source();
    world.source(second).set_resource(track);
    world.source(second).set_spatial(false);
    const AudioPlaybackHandle crowded = world.play(second);
    world.update(0.01F);
    VOXEL_CHECK(world.status(crowded).virtualized);
    VOXEL_CHECK(!world.status(playing).virtualized);

    world.stop(crowded);
    world.stop(playing);
    world.update(0.0F);
    static_cast<void>(world.render(output));
    world.update(0.0F);
    VOXEL_CHECK(world.playbacks().empty());

    const AudioSourceHandle again = world.create_source();
    world.source(again).set_resource(track);
    world.source(again).set_spatial(false);
    const AudioPlaybackHandle reused = world.play(again);
    world.update(0.0F);
    VOXEL_CHECK(!world.status(reused).virtualized);

    const std::filesystem::path brief = write_wav("brief.wav", 2400, 2);
    const AudioClipHandle chime = world.add_streaming_clip(brief);
    VOXEL_CHECK(world.clip_info(chime).channels == 2);
    VOXEL_CHECK(resolved_stream_policy(AudioStreamPolicy::Automatic,
                                       read_audio_clip_info(brief)) ==
                AudioStreamPolicy::Decompressed);

    std::error_code failed;
    std::filesystem::remove_all(path.parent_path(), failed);
}

} // namespace voxel::test
