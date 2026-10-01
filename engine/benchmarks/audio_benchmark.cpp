#include <chrono>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/static_body.hpp>

namespace {

using Clock = std::chrono::steady_clock;

/** @brief Returns the milliseconds elapsed since @p start. */
[[nodiscard]] double milliseconds_since(Clock::time_point start) {
    return std::chrono::duration<double, std::milli>(Clock::now() - start)
        .count();
}

/** Size of an audio benchmark scene: source, zone and wall counts and
 * obstruction queries per frame. */
struct SceneShape {
    const char* name;
    std::size_t sources;
    std::size_t zones;
    std::size_t walls;
    std::uint32_t queries_per_frame;
};

/** @brief Creates a mono 48 kHz clip of @p frames frames at constant amplitude.
 */
[[nodiscard]] voxel::AudioClip tone(std::int64_t frames) {
    voxel::AudioClipInfo info;
    info.sample_rate = 48000;
    info.channels = 1;
    info.frames = voxel::AudioFrames{frames};
    return voxel::AudioClip{
        info, std::vector<float>(static_cast<std::size_t>(frames), 0.25F)};
}

/** @brief Populates @p scene with the audio sources, zones and wall bodies
 * described by @p shape. */
void build(voxel::Scene& scene, const SceneShape& shape) {
    voxel::AudioWorldConfig config;
    config.backend = voxel::AudioBackendKind::Null;
    config.voice_budget = 64;
    scene.configure_audio(config);
    scene.audio().obstruction_settings().queries_per_frame =
        shape.queries_per_frame;

    const voxel::AudioResourceHandle resource =
        scene.audio().add_clip_resource(scene.audio().add_clip(tone(48000)));

    const voxel::EntityHandle head =
        scene.create_entity(voxel::EntityConfig{"Listener"});
    static_cast<void>(scene.create_audio_listener(head));

    for (std::size_t index = 0; index < shape.sources; ++index) {
        const auto angle = static_cast<float>(index) * 0.37F;
        const float radius = 2.0F + (static_cast<float>(index % 19) * 1.5F);
        voxel::Transform pose{};
        pose.origin = voxel::Vec3{std::cos(angle) * radius, 0.0F,
                                  std::sin(angle) * radius};
        const voxel::EntityHandle entity = scene.create_entity(
            voxel::EntityConfig{"Source" + std::to_string(index)});
        scene.set_entity_transform(entity, pose);
        const voxel::AudioSourceHandle source =
            scene.create_audio_source(entity);
        voxel::AudioSource& value = scene.audio().source(source);
        value.set_resource(resource);
        value.set_looping(true);
        value.set_priority(static_cast<std::int32_t>(index % 8));
        value.set_attenuation(voxel::AudioAttenuation{
            voxel::AudioRolloff::InverseDistance, 1.0F, 60.0F});
        static_cast<void>(scene.audio().play(source));
    }

    for (std::size_t index = 0; index < shape.zones; ++index) {
        const voxel::EntityHandle entity = scene.create_entity(
            voxel::EntityConfig{"Zone" + std::to_string(index)});
        voxel::Transform pose{};
        pose.origin = voxel::Vec3{static_cast<float>(index) * 6.0F, 0.0F, 0.0F};
        scene.set_entity_transform(entity, pose);
        const voxel::AudioZoneHandle zone = scene.create_audio_zone(entity);
        voxel::AudioZoneSettings settings;
        settings.half_extents = voxel::Vec3{4.0F, 3.0F, 4.0F};
        settings.priority = static_cast<std::int32_t>(index % 3);
        settings.environment.reverb.send = 0.4F;
        settings.environment.high_frequency_damping = 0.3F;
        scene.audio().zone(zone).set_settings(settings);
    }

    for (std::size_t index = 0; index < shape.walls; ++index) {
        const voxel::EntityHandle entity = scene.create_entity(
            voxel::EntityConfig{"Wall" + std::to_string(index)});
        voxel::Transform pose{};
        const std::size_t column = index % 8;
        const std::size_t row = index / 8;
        pose.origin =
            voxel::Vec3{(static_cast<float>(column) * 3.0F) - 12.0F, 0.0F,
                        (static_cast<float>(row) * 3.0F) - 6.0F};
        scene.set_entity_transform(entity, pose);
        const voxel::StaticBodyHandle body = scene.create_static_body(entity);
        static_cast<void>(scene.static_body(body).add_box(voxel::BoxShape{
            voxel::Vec3{0.3F, 2.0F, 2.0F}, voxel::Transform{}}));
    }
    scene.resolve_transforms();
}

/** @brief Times @p frames frames of transform resolution, obstruction casts and
 * audio update on a @p shape scene and prints the result. */
void run(const SceneShape& shape, std::size_t frames) {
    voxel::Scene scene;
    build(scene, shape);

    const Clock::time_point start = Clock::now();
    std::size_t queries = 0;
    for (std::size_t frame = 0; frame < frames; ++frame) {
        scene.resolve_transforms();
        const voxel::SceneAudioStats cast =
            voxel::resolve_audio_obstruction(scene);
        queries += cast.queries;
        scene.audio().update(1.0F / 60.0F);
    }
    const double elapsed = milliseconds_since(start);
    const voxel::AudioStats& stats = scene.audio().stats();
    std::printf(
        "%-18s sources %3zu zones %2zu walls %2zu | %6.3f ms/frame | audible "
        "%2zu virtual %2zu | rays/frame %4.1f | dropped %zu\n",
        shape.name, shape.sources, shape.zones, shape.walls,
        elapsed / static_cast<double>(frames), stats.audible_voices,
        stats.virtual_voices,
        static_cast<double>(queries) / static_cast<double>(frames),
        stats.dropped_commands);
}

/** @brief Times @p blocks renders of 1024-frame mix blocks and prints the cost
 * as a share of real time. */
void run_mix(std::size_t blocks) {
    voxel::Scene scene;
    build(scene, SceneShape{"mix", 32, 4, 8, 8});
    scene.audio().update(1.0F / 60.0F);

    std::vector<float> output(std::size_t{1024} * voxel::audio_channel_count,
                              0.0F);
    const Clock::time_point start = Clock::now();
    for (std::size_t block = 0; block < blocks; ++block) {
        static_cast<void>(scene.audio().render(output));
    }
    const double elapsed = milliseconds_since(start);
    const double audio_seconds = static_cast<double>(blocks) * 1024.0 / 48000.0;
    std::printf("%-18s %6.3f ms per 1024-frame block | %5.2f%% of real time\n",
                "mix", elapsed / static_cast<double>(blocks),
                (elapsed / 1000.0) / audio_seconds * 100.0);
}

} // namespace

/** @brief Runs each audio scene shape and the mix benchmark, returning nonzero
 * when an exception escapes. */
int main() {
    try {
        for (int repeat = 0; repeat < 3; ++repeat) {
            run(SceneShape{"outdoor", 64, 2, 0, 8}, 600);
            run(SceneShape{"indoor", 48, 12, 24, 8}, 600);
            run(SceneShape{"indoor budget 32", 48, 12, 24, 32}, 600);
            run(SceneShape{"crowded", 256, 24, 24, 8}, 300);
        }
        run_mix(400);
    } catch (const std::exception& error) {
        std::printf("audio benchmark failed: %s\n", error.what());
        return 1;
    }
    return 0;
}
