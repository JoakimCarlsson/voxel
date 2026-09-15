#include "tests/check.hpp"

#include <algorithm>
#include <cmath>
#include <vector>
#include <voxel/audio_world.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] AudioClip flat_clip(float value, std::int64_t frames) {
    AudioClipInfo info;
    info.sample_rate = 48000;
    info.channels = 1;
    info.frames = AudioFrames{frames};
    return AudioClip{
        info, std::vector<float>(static_cast<std::size_t>(frames), value)};
}

[[nodiscard]] float peak(const std::vector<float>& block) {
    float found = 0.0F;
    for (const float sample : block) {
        found = std::max(found, std::fabs(sample));
    }
    return found;
}

[[nodiscard]] AudioWorldConfig offline(std::uint32_t voices = 8) {
    AudioWorldConfig config;
    config.backend = AudioBackendKind::Offline;
    config.voice_budget = voices;
    config.ramp_seconds = 0.0F;
    return config;
}

} // namespace

void test_audio_world() {
    VOXEL_CHECK(audio_backend_key(AudioBackendKind::Null) == "null");
    VOXEL_CHECK(audio_backend_key(AudioBackendKind::Offline) == "offline");
    VOXEL_CHECK(audio_backend_key(AudioBackendKind::Device) == "device");

    AudioWorld world{offline()};
    VOXEL_CHECK(world.backend() == AudioBackendKind::Offline);
    VOXEL_CHECK(world.sample_rate() == audio_default_sample_rate);
    VOXEL_CHECK(world.clock().value == 0);
    VOXEL_CHECK(world.buses().size() == 5);
    VOXEL_CHECK(world.master_bus() == world.find_bus(audio_buses::master));
    VOXEL_CHECK(world.has_bus(world.find_bus(audio_buses::ui)));
    VOXEL_CHECK(!world.find_bus("nothing").valid());
    VOXEL_CHECK(throws<std::out_of_range>(
        [&world] { static_cast<void>(world.bus(AudioBusId{})); }));

    const AudioBusId dialogue = world.create_bus("dialogue");
    VOXEL_CHECK(world.buses().size() == 6);
    VOXEL_CHECK(world.create_bus("dialogue") == dialogue);
    world.bus(dialogue).set_gain(-4.0F);
    VOXEL_CHECK(approx(world.bus(dialogue).gain(), 0.0F));
    world.bus(dialogue).set_low_pass(4.0F);
    VOXEL_CHECK(approx(world.bus(dialogue).low_pass(), 1.0F));
    world.bus(dialogue).set_reverb_send(-1.0F);
    VOXEL_CHECK(approx(world.bus(dialogue).reverb_send(), 0.0F));
    world.bus(dialogue).set_muted(true);
    VOXEL_CHECK(world.bus(dialogue).muted());
    VOXEL_CHECK(world.bus(dialogue).name() == "dialogue");

    const AudioClipHandle clip = world.add_clip(flat_clip(0.5F, 4800));
    VOXEL_CHECK(world.has_clip(clip));
    VOXEL_CHECK(world.clip_info(clip).frames.value == 4800);
    VOXEL_CHECK(world.clips().size() == 1);
    VOXEL_CHECK(throws<std::out_of_range>(
        [&world] { static_cast<void>(world.clip_info(AudioClipHandle{})); }));

    const AudioResourceHandle resource = world.add_clip_resource(clip);
    VOXEL_CHECK(world.has_resource(resource));
    VOXEL_CHECK(world.resource_clip(resource) == clip);

    const AudioListenerHandle ear = world.create_listener();
    VOXEL_CHECK(world.active_listener() == ear);
    VOXEL_CHECK(world.find_active_listener() != nullptr);
    world.listener(ear).set_gain(-1.0F);
    VOXEL_CHECK(approx(world.listener(ear).gain(), 0.0F));
    world.listener(ear).set_gain(1.0F);
    VOXEL_CHECK(approx(world.listener(ear).forward(), Vec3{0.0F, 0.0F, -1.0F}));

    const AudioSourceHandle source = world.create_source();
    VOXEL_CHECK(world.has_source(source));
    VOXEL_CHECK(world.source(source).bus() ==
                world.find_bus(audio_buses::effects));
    world.source(source).set_resource(resource);
    world.source(source).set_spatial(false);
    world.source(source).set_gain(-2.0F);
    VOXEL_CHECK(approx(world.source(source).gain(), 0.0F));
    world.source(source).set_gain(1.0F);
    world.source(source).set_pitch(100.0F);
    VOXEL_CHECK(approx(world.source(source).pitch(), 8.0F));
    world.source(source).set_pitch(1.0F);

    const AudioPlaybackHandle playback = world.play(source);
    VOXEL_CHECK(playback.valid());
    VOXEL_CHECK(world.status(playback).state == AudioPlaybackState::Playing);
    world.update(0.0F);
    VOXEL_CHECK(!world.status(playback).virtualized);

    std::vector<float> block(480 * audio_channel_count, 0.0F);
    VOXEL_CHECK(world.render(block) == 480);
    VOXEL_CHECK(peak(block) > 0.4F);
    VOXEL_CHECK(world.clock().value == 480);

    world.pause(playback);
    VOXEL_CHECK(world.status(playback).state == AudioPlaybackState::Paused);
    std::ranges::fill(block, 0.0F);
    static_cast<void>(world.render(block));
    VOXEL_CHECK(approx(peak(block), 0.0F));
    world.resume(playback);
    static_cast<void>(world.render(block));
    VOXEL_CHECK(peak(block) > 0.4F);

    world.set_suspended(true);
    world.update(0.0F);
    std::ranges::fill(block, 0.0F);
    static_cast<void>(world.render(block));
    VOXEL_CHECK(approx(peak(block), 0.0F));
    world.set_suspended(false);
    world.update(0.0F);

    world.stop(playback);
    world.update(0.0F);
    VOXEL_CHECK(world.finished().size() == 1);
    VOXEL_CHECK(world.finished().front() == playback);
    VOXEL_CHECK(world.status(playback).state == AudioPlaybackState::Finished);
    world.update(0.0F);
    VOXEL_CHECK(world.finished().empty());
    VOXEL_CHECK(world.status(playback).state == AudioPlaybackState::Invalid);
    VOXEL_CHECK(world.playbacks().empty());

    AudioOneShot shot;
    shot.resource = resource;
    shot.position = Vec3{0.0F, 0.0F, -2.0F};
    shot.spatial = true;
    shot.gain = 1.0F;
    const AudioPlaybackHandle one = world.play_one_shot(shot);
    VOXEL_CHECK(one.valid());
    world.update(0.0F);
    VOXEL_CHECK(world.stats().voices == 1);
    std::ranges::fill(block, 0.0F);
    static_cast<void>(world.render(block));
    VOXEL_CHECK(peak(block) > 0.0F);
    for (int index = 0; index < 32; ++index) {
        static_cast<void>(world.render(block));
        world.update(0.01F);
    }
    VOXEL_CHECK(world.status(one).state != AudioPlaybackState::Playing);

    AudioOneShot missing;
    VOXEL_CHECK(!world.play_one_shot(missing).valid());
    VOXEL_CHECK(!world.play(AudioSourceHandle{}).valid());

    world.destroy_source(source);
    VOXEL_CHECK(!world.has_source(source));
    world.destroy_clip(clip);
    world.update(0.0F);
    world.update(0.0F);
    VOXEL_CHECK(!world.has_clip(clip));

    AudioWorld budgeted{offline(2)};
    const AudioClipHandle loop = budgeted.add_clip(flat_clip(0.4F, 48000));
    const AudioResourceHandle looping = budgeted.add_clip_resource(loop);
    static_cast<void>(budgeted.create_listener());
    std::vector<AudioPlaybackHandle> voices;
    for (int index = 0; index < 5; ++index) {
        const AudioSourceHandle handle = budgeted.create_source();
        budgeted.source(handle).set_resource(looping);
        budgeted.source(handle).set_looping(true);
        budgeted.source(handle).set_spatial(false);
        budgeted.source(handle).set_priority(index);
        voices.push_back(budgeted.play(handle));
    }
    budgeted.update(0.0F);
    std::size_t real = 0;
    std::size_t virtualized = 0;
    for (const AudioPlaybackHandle handle : voices) {
        if (budgeted.status(handle).virtualized) {
            ++virtualized;
        } else {
            ++real;
        }
    }
    VOXEL_CHECK(real == 2);
    VOXEL_CHECK(virtualized == 3);
    VOXEL_CHECK(!budgeted.status(voices[4]).virtualized);
    VOXEL_CHECK(!budgeted.status(voices[3]).virtualized);
    VOXEL_CHECK(budgeted.status(voices[0]).virtualized);
    VOXEL_CHECK(budgeted.stats().virtual_voices == 3);

    budgeted.source(budgeted.sources().front()).set_priority(100);
    budgeted.update(0.016F);
    budgeted.update(0.016F);
    VOXEL_CHECK(budgeted.stats().stolen_voices > 0);

    budgeted.stop_all();
    budgeted.update(0.0F);
    VOXEL_CHECK(budgeted.finished().size() == 5);
    budgeted.update(0.0F);
    VOXEL_CHECK(budgeted.playbacks().empty());

    AudioWorld silent;
    VOXEL_CHECK(silent.backend() == AudioBackendKind::Null);
    const AudioClipHandle ticking = silent.add_clip(flat_clip(0.2F, 4800));
    const AudioResourceHandle tick = silent.add_clip_resource(ticking);
    const AudioSourceHandle emitter = silent.create_source();
    silent.source(emitter).set_resource(tick);
    silent.source(emitter).set_spatial(false);
    static_cast<void>(silent.play(emitter));
    silent.update(0.016F);
    VOXEL_CHECK(silent.clock().value > 0);
    VOXEL_CHECK(silent.stats().rendered_frames > 0);

    silent.set_master_gain(-1.0F);
    VOXEL_CHECK(approx(silent.master_gain(), 0.0F));
    silent.set_master_gain(1.0F);

    AudioWorld requested{[] {
        AudioWorldConfig config;
        config.backend = AudioBackendKind::Device;
        config.device_name = "a device that does not exist";
        return config;
    }()};
    VOXEL_CHECK(requested.backend() == AudioBackendKind::Null ||
                requested.backend() == AudioBackendKind::Device);
    if (requested.backend() == AudioBackendKind::Null) {
        VOXEL_CHECK(!requested.diagnostic().empty());
    }
}

} // namespace voxel::test
