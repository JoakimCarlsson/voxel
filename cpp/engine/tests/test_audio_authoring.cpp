#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <algorithm>
#include <string>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel::test {
namespace {

struct AudioFixture {
    Fixture base;
    Guid clip_asset{generate_guid()};
    Guid resource_asset{generate_guid()};

    AudioFixture() {
        AudioClipInfo info;
        info.sample_rate = 48000;
        info.channels = 1;
        info.frames = AudioFrames{4800};
        base.assets.add_audio_clip(
            "audio/step.wav", AudioClip{info, std::vector<float>(4800, 0.25F)});
        base.assets.index().add(clip_asset, "audio/step.wav");

        AudioResourceAsset resource;
        resource.id = resource_asset;
        resource.mode = AudioSelectionMode::Sequential;
        resource.avoid_recent = 0;
        AudioResourceEntry entry;
        entry.id = generate_guid();
        entry.clip = AssetReference{clip_asset, "audio/step.wav"};
        resource.entries.push_back(entry);
        base.assets.add_audio_resource("audio/steps.audio",
                                       std::move(resource));
    }

    [[nodiscard]] ComponentRecord source_component(bool autoplay) const {
        ComponentRecord record =
            make_component(*base.registry.find(component_keys::audio_source));
        record.set("resource", make_asset_ref(AssetReference{
                                   resource_asset, "audio/steps.audio"}));
        record.set("autoplay", make_bool(autoplay));
        record.set("spatial", make_bool(false));
        return record;
    }

    [[nodiscard]] ComponentRecord listener_component() const {
        return make_component(
            *base.registry.find(component_keys::audio_listener));
    }

    [[nodiscard]] ComponentRecord zone_component() const {
        return make_component(*base.registry.find(component_keys::audio_zone));
    }
};

[[nodiscard]] bool mentions(const std::vector<DocumentDiagnostic>& problems,
                            std::string_view needle) {
    return std::ranges::any_of(
        problems, [needle](const DocumentDiagnostic& problem) {
            return problem.message.find(needle) != std::string::npos;
        });
}

} // namespace

void test_audio_authoring() {
    AudioFixture fixture;
    const ComponentRegistry& registry = fixture.base.registry;
    VOXEL_CHECK(registry.find(component_keys::audio_source) != nullptr);
    VOXEL_CHECK(registry.find(component_keys::audio_listener) != nullptr);
    VOXEL_CHECK(registry.find(component_keys::audio_zone) != nullptr);
    VOXEL_CHECK(registry.adapter(component_keys::audio_source) != nullptr);
    VOXEL_CHECK(registry.find(component_keys::audio_source)->category ==
                "Audio");
    VOXEL_CHECK(!registry.find(component_keys::audio_source)->allow_multiple);

    EntityDocument document;
    EntityRecord speaker = make_entity("Speaker");
    speaker.transform.origin = Vec3{2.0F, 0.0F, 0.0F};
    speaker.components.push_back(fixture.source_component(true));
    const Guid speaker_id = speaker.id;
    EntityRecord head = make_entity("Head");
    head.components.push_back(fixture.listener_component());
    EntityRecord room = make_entity("Room");
    room.components.push_back(fixture.zone_component());
    document.entities.push_back(std::move(speaker));
    document.entities.push_back(std::move(head));
    document.entities.push_back(std::move(room));

    VOXEL_CHECK(validate_document(document, registry).empty());
    VOXEL_CHECK(validate_audio_document(document, registry).empty());

    Scene scene;
    AudioWorldConfig config;
    config.backend = AudioBackendKind::Offline;
    config.ramp_seconds = 0.0F;
    scene.configure_audio(config);

    const RealizeInput input{scene, fixture.base.assets, registry};
    const Realization realized = realize_document(input, document, {});
    VOXEL_CHECK(realized.diagnostics.empty());
    VOXEL_CHECK(scene.audio_sources().size() == 1);
    VOXEL_CHECK(scene.audio_listeners().size() == 1);
    VOXEL_CHECK(scene.audio_zones().size() == 1);

    const EntityHandle entity = realized_entity(realized, {}, speaker_id);
    const AudioSourceHandle source = scene.find_audio_source(entity);
    VOXEL_CHECK(source.valid());
    VOXEL_CHECK(scene.audio().source(source).resource().valid());
    VOXEL_CHECK(scene.audio().source(source).bus() ==
                scene.audio().find_bus(audio_buses::effects));
    VOXEL_CHECK(!scene.audio().source(source).spatial());
    VOXEL_CHECK(scene.audio().playbacks().size() == 1);
    scene.resolve_transforms();
    VOXEL_CHECK(approx(scene.audio().source(source).position(),
                       Vec3{2.0F, 0.0F, 0.0F}));

    const AudioResourceHandle shared = audio_resource_handle(
        scene.audio(), fixture.base.assets,
        AssetReference{fixture.resource_asset, "audio/steps.audio"});
    VOXEL_CHECK(shared == scene.audio().source(source).resource());

    SceneAsset asset;
    asset.content = document;
    asset.settings.acoustics.reverb.send = 0.6F;
    asset.settings.acoustics.high_frequency_damping = 0.3F;
    asset.settings.acoustics.ambient_gain = 0.4F;
    const SceneAsset parsed = read_scene_text(write_scene_text(asset));
    VOXEL_CHECK(parsed.settings.acoustics == asset.settings.acoustics);
    VOXEL_CHECK(parsed.settings == asset.settings);

    destroy_realization(scene, realized);
    Scene levelled;
    levelled.configure_audio(config);
    const RealizeInput level_input{levelled, fixture.base.assets, registry};
    const Realization level = realize_scene(level_input, asset);
    VOXEL_CHECK(levelled.audio().default_environment() ==
                asset.settings.acoustics);
    VOXEL_CHECK(levelled.audio().environment() == asset.settings.acoustics);
    destroy_realization(levelled, level);

    VOXEL_CHECK(scene.audio_sources().empty());
    VOXEL_CHECK(scene.audio_listeners().empty());
    VOXEL_CHECK(scene.audio_zones().empty());

    EntityDocument twin;
    EntityRecord first = make_entity("First");
    first.components.push_back(fixture.listener_component());
    EntityRecord second = make_entity("Second");
    second.components.push_back(fixture.listener_component());
    twin.entities.push_back(std::move(first));
    twin.entities.push_back(std::move(second));
    const std::vector<DocumentDiagnostic> duplicated =
        validate_audio_document(twin, registry);
    VOXEL_CHECK(duplicated.size() == 2);
    VOXEL_CHECK(mentions(duplicated, "more than one audio listener"));

    EntityDocument broken;
    EntityRecord bad = make_entity("Bad");
    ComponentRecord record = fixture.source_component(false);
    record.set("minimum_distance", make_float(10.0F));
    record.set("maximum_distance", make_float(1.0F));
    record.set("cone_inner_degrees", make_float(200.0F));
    record.set("cone_outer_degrees", make_float(100.0F));
    record.set("bus", make_enum("nowhere"));
    bad.components.push_back(std::move(record));
    ComponentRecord zone = fixture.zone_component();
    zone.set("half_extents", make_vec3(Vec3{-1.0F, 1.0F, 1.0F}));
    bad.components.push_back(std::move(zone));
    broken.entities.push_back(std::move(bad));
    const std::vector<DocumentDiagnostic> problems =
        validate_audio_document(broken, registry);
    VOXEL_CHECK(problems.size() == 4);
    VOXEL_CHECK(mentions(problems, "distance range"));
    VOXEL_CHECK(mentions(problems, "cone range"));
    VOXEL_CHECK(mentions(problems, "unknown bus"));
    VOXEL_CHECK(mentions(problems, "negative half extents"));
}

} // namespace voxel::test
