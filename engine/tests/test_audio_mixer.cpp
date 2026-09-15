#include "audio/mixer.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <cmath>
#include <vector>
#include <voxel/audio_clip.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] AudioClip constant_clip(float value, std::int64_t frames,
                                      std::uint32_t channels = 1,
                                      std::uint32_t rate = 48000) {
    AudioClipInfo info;
    info.sample_rate = rate;
    info.channels = channels;
    info.frames = AudioFrames{frames};
    std::vector<float> samples(static_cast<std::size_t>(frames) * channels,
                               value);
    return AudioClip{info, std::move(samples)};
}

[[nodiscard]] float peak(const std::vector<float>& block) {
    float found = 0.0F;
    for (const float sample : block) {
        found = std::max(found, std::fabs(sample));
    }
    return found;
}

} // namespace

void test_audio_mixer() {
    const AudioClip clip = constant_clip(0.5F, 480);

    Mixer mixer{48000, 4, 4, 64, 0.0F};
    VOXEL_CHECK(mixer.voice_capacity() == 4);
    VOXEL_CHECK(mixer.sample_rate() == 48000);
    VOXEL_CHECK(mixer.clock() == 0);

    MixerCommand bus;
    bus.kind = MixerCommandKind::Bus;
    bus.bus = 0;
    bus.bus_settings = AudioBusSettings{1.0F, false, 1.0F, 0.0F};
    VOXEL_CHECK(mixer.submit(bus));

    MixerCommand start;
    start.kind = MixerCommandKind::Start;
    start.voice = 0;
    start.generation = 1;
    start.bus = 0;
    start.clip = &clip;
    start.parameters = VoiceParameters{1.0F, 1.0F, 1.0F, 1.0F, 0.0F, false};
    VOXEL_CHECK(mixer.submit(start));

    std::vector<float> block(240 * audio_channel_count, 0.0F);
    VOXEL_CHECK(mixer.render(block) == 240);
    VOXEL_CHECK(mixer.clock() == 240);
    VOXEL_CHECK(mixer.rendered_frames() == 240);
    VOXEL_CHECK(approx(block[0], 0.5F, 1e-3F));
    VOXEL_CHECK(approx(block[1], 0.5F, 1e-3F));
    VOXEL_CHECK(approx(peak(block), 0.5F, 1e-3F));
    VOXEL_CHECK(mixer.active_voices() == 1);

    MixerEvent event;
    VOXEL_CHECK(!mixer.take_event(event));

    VOXEL_CHECK(mixer.render(block) == 240);
    VOXEL_CHECK(approx(peak(block), 0.5F, 1e-3F));
    VOXEL_CHECK(!mixer.take_event(event));

    std::ranges::fill(block, 0.0F);
    VOXEL_CHECK(mixer.render(block) == 240);
    VOXEL_CHECK(approx(peak(block), 0.0F));
    VOXEL_CHECK(mixer.active_voices() == 0);
    VOXEL_CHECK(mixer.take_event(event));
    VOXEL_CHECK(event.kind == MixerEventKind::Finished);
    VOXEL_CHECK(event.voice == 0);
    VOXEL_CHECK(event.generation == 1);
    VOXEL_CHECK(event.clip == &clip);
    VOXEL_CHECK(!mixer.take_event(event));

    start.generation = 2;
    start.looping = true;
    VOXEL_CHECK(mixer.submit(start));
    for (int index = 0; index < 8; ++index) {
        std::ranges::fill(block, 0.0F);
        VOXEL_CHECK(mixer.render(block) == 240);
        VOXEL_CHECK(approx(peak(block), 0.5F, 1e-3F));
    }
    VOXEL_CHECK(mixer.active_voices() == 1);

    MixerCommand quieter;
    quieter.kind = MixerCommandKind::Update;
    quieter.voice = 0;
    quieter.generation = 2;
    quieter.bus = 0;
    quieter.looping = true;
    quieter.parameters = VoiceParameters{0.0F, 0.0F, 1.0F, 1.0F, 0.0F, false};
    VOXEL_CHECK(mixer.submit(quieter));
    std::ranges::fill(block, 0.0F);
    static_cast<void>(mixer.render(block));
    VOXEL_CHECK(approx(peak(block), 0.0F));

    MixerCommand stop;
    stop.kind = MixerCommandKind::Stop;
    stop.voice = 0;
    stop.generation = 2;
    VOXEL_CHECK(mixer.submit(stop));
    static_cast<void>(mixer.render(block));
    VOXEL_CHECK(mixer.take_event(event));
    VOXEL_CHECK(event.kind == MixerEventKind::Released);

    Mixer ramping{48000, 2, 2, 32, 0.01F};
    MixerCommand busy;
    busy.kind = MixerCommandKind::Bus;
    busy.bus = 0;
    busy.bus_settings = AudioBusSettings{};
    VOXEL_CHECK(ramping.submit(busy));
    MixerCommand voice = start;
    voice.generation = 3;
    voice.looping = true;
    voice.parameters = VoiceParameters{1.0F, 1.0F, 1.0F, 1.0F, 0.0F, false};
    VOXEL_CHECK(ramping.submit(voice));
    std::vector<float> ramp(16 * audio_channel_count, 0.0F);
    static_cast<void>(ramping.render(ramp));
    VOXEL_CHECK(ramp[0] < ramp[ramp.size() - 2]);
    VOXEL_CHECK(ramp[0] < 0.5F);

    Mixer bounded{48000, 1, 1, 4, 0.0F};
    bool refused = false;
    for (int index = 0; index < 16; ++index) {
        MixerCommand flood;
        flood.kind = MixerCommandKind::Master;
        flood.master_gain = 1.0F;
        if (!bounded.submit(flood)) {
            refused = true;
            break;
        }
    }
    VOXEL_CHECK(refused);

    Mixer paused{48000, 1, 1, 16, 0.0F};
    MixerCommand simple = start;
    simple.generation = 4;
    simple.looping = true;
    VOXEL_CHECK(paused.submit(busy));
    VOXEL_CHECK(paused.submit(simple));
    MixerCommand hold;
    hold.kind = MixerCommandKind::Pause;
    hold.voice = 0;
    hold.generation = 4;
    VOXEL_CHECK(paused.submit(hold));
    std::vector<float> quiet(32 * audio_channel_count, 0.0F);
    static_cast<void>(paused.render(quiet));
    VOXEL_CHECK(approx(peak(quiet), 0.0F));
    MixerCommand go;
    go.kind = MixerCommandKind::Resume;
    go.voice = 0;
    go.generation = 4;
    VOXEL_CHECK(paused.submit(go));
    static_cast<void>(paused.render(quiet));
    VOXEL_CHECK(peak(quiet) > 0.1F);

    Mixer advancing{48000, 1, 1, 16, 0.0F};
    advancing.advance(1000);
    VOXEL_CHECK(advancing.clock() == 1000);
    VOXEL_CHECK(advancing.rendered_frames() == 1000);
}

} // namespace voxel::test
