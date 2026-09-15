#include "tests/check.hpp"

#include <stdexcept>
#include <vector>
#include <voxel/scene.hpp>
#include <voxel/scene_audio.hpp>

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

} // namespace

void test_scene_audio() {
    Scene scene;
    AudioWorldConfig config;
    config.backend = AudioBackendKind::Offline;
    config.ramp_seconds = 0.0F;
    scene.configure_audio(config);
    VOXEL_CHECK(scene.audio().backend() == AudioBackendKind::Offline);

    const EntityHandle speaker = scene.create_entity(EntityConfig{"Speaker"});
    const EntityHandle head = scene.create_entity(EntityConfig{"Head"});
    scene.set_entity_transform(speaker,
                               Transform{Basis{}, Vec3{3.0F, 0.0F, 0.0F}});

    const AudioSourceHandle source = scene.create_audio_source(speaker);
    const AudioListenerHandle listener = scene.create_audio_listener(head);
    const AudioZoneHandle zone = scene.create_audio_zone(head);
    VOXEL_CHECK(scene.find_audio_source(speaker) == source);
    VOXEL_CHECK(scene.find_audio_listener(head) == listener);
    VOXEL_CHECK(scene.find_audio_zone(head) == zone);
    VOXEL_CHECK(scene.audio_source_entity(source) == speaker);
    VOXEL_CHECK(scene.audio_listener_entity(listener) == head);
    VOXEL_CHECK(scene.audio_zone_entity(zone) == head);
    VOXEL_CHECK(scene.audio_sources().size() == 1);
    VOXEL_CHECK(scene.audio_listeners().size() == 1);
    VOXEL_CHECK(scene.audio_zones().size() == 1);
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, speaker] {
        static_cast<void>(scene.create_audio_source(speaker));
    }));
    VOXEL_CHECK(throws<std::runtime_error>(
        [&scene, &config] { scene.configure_audio(config); }));

    scene.resolve_transforms();
    VOXEL_CHECK(approx(scene.audio().source(source).position(),
                       Vec3{3.0F, 0.0F, 0.0F}));

    scene.set_entity_transform(speaker,
                               Transform{Basis{}, Vec3{-4.0F, 0.0F, 0.0F}});
    scene.resolve_transforms();
    VOXEL_CHECK(approx(scene.audio().source(source).position(),
                       Vec3{-4.0F, 0.0F, 0.0F}));

    const AudioClipHandle clip = scene.audio().add_clip(flat_clip(0.5F, 48000));
    const AudioResourceHandle resource = scene.audio().add_clip_resource(clip);
    scene.audio().source(source).set_resource(resource);
    scene.audio().source(source).set_looping(true);
    scene.audio().source(source).set_attenuation(
        AudioAttenuation{AudioRolloff::None, 1.0F, 100.0F});
    const AudioPlaybackHandle playback = scene.audio().play(source);
    VOXEL_CHECK(playback.valid());

    submit_scene_audio(scene, 1.0F / 60.0F);
    VOXEL_CHECK(scene.audio().stats().voices == 1);

    const SceneAudioStats queries = resolve_audio_obstruction(scene);
    VOXEL_CHECK(queries.queries >= 1);
    VOXEL_CHECK(queries.obstructed == 0);
    VOXEL_CHECK(approx(scene.audio().source(source).obstruction(), 0.0F));

    const EntityHandle wall = scene.create_entity(EntityConfig{"Wall"});
    scene.set_entity_transform(wall,
                               Transform{Basis{}, Vec3{-2.0F, 0.0F, 0.0F}});
    const StaticBodyHandle blocker = scene.create_static_body(wall);
    static_cast<void>(scene.static_body(blocker).add_box(
        BoxShape{Vec3{0.5F, 4.0F, 4.0F}, Transform{}}));
    scene.resolve_transforms();
    submit_scene_audio(scene, 1.0F / 60.0F);
    const SceneAudioStats blocked = resolve_audio_obstruction(scene);
    VOXEL_CHECK(blocked.queries >= 1);
    VOXEL_CHECK(blocked.obstructed == blocked.queries);
    VOXEL_CHECK(approx(scene.audio().source(source).obstruction(), 1.0F));
    for (int index = 0; index < 60; ++index) {
        submit_scene_audio(scene, 1.0F / 60.0F);
    }
    scene.destroy_entity(wall);
    scene.resolve_transforms();
    submit_scene_audio(scene, 1.0F / 60.0F);
    static_cast<void>(resolve_audio_obstruction(scene));
    VOXEL_CHECK(approx(scene.audio().source(source).obstruction(), 0.0F));

    scene.audio().set_default_environment(AudioEnvironment{});

    scene.audio().obstruction_settings().enabled = false;
    submit_scene_audio(scene, 1.0F / 60.0F);
    VOXEL_CHECK(scene.audio().obstruction_queries().empty());
    scene.audio().obstruction_settings().enabled = true;

    AudioZoneSettings cave;
    cave.half_extents = Vec3{50.0F, 50.0F, 50.0F};
    cave.transition_seconds = 0.0F;
    cave.environment.reverb.send = 0.9F;
    cave.environment.high_frequency_damping = 0.5F;
    scene.audio().zone(zone).set_settings(cave);
    submit_scene_audio(scene, 1.0F / 60.0F);
    VOXEL_CHECK(approx(scene.audio().environment().reverb.send, 0.9F));
    VOXEL_CHECK(
        approx(scene.audio().environment().high_frequency_damping, 0.5F));

    scene.audio().set_default_environment(AudioEnvironment{});
    scene.destroy_audio_zone(zone);
    VOXEL_CHECK(!scene.find_audio_zone(head).valid());
    submit_scene_audio(scene, 1.0F);
    VOXEL_CHECK(approx(scene.audio().environment().reverb.send, 0.0F));

    std::vector<float> block(std::size_t{256} * audio_channel_count, 0.0F);
    VOXEL_CHECK(scene.audio().render(block) == 256);

    scene.destroy_entity(speaker);
    VOXEL_CHECK(!scene.audio().has_source(source));
    VOXEL_CHECK(scene.audio_sources().empty());
    submit_scene_audio(scene, 1.0F / 60.0F);
    VOXEL_CHECK(scene.audio().status(playback).state !=
                AudioPlaybackState::Playing);

    scene.destroy_entity(head);
    VOXEL_CHECK(scene.audio_listeners().empty());
    VOXEL_CHECK(!scene.audio().active_listener().valid());
    submit_scene_audio(scene, 1.0F / 60.0F);
}

} // namespace voxel::test
