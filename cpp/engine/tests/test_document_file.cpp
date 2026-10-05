#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <filesystem>
#include <fstream>
#include <stdexcept>
#include <string>
#include <system_error>
#include <voxel/document_file.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] std::filesystem::path scratch(const char* name) {
    std::error_code failed;
    const std::filesystem::path directory =
        std::filesystem::temp_directory_path(failed) / "voxel_document_tests";
    std::filesystem::create_directories(directory, failed);
    return directory / name;
}

[[nodiscard]] std::string read_all(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary};
    return std::string{std::istreambuf_iterator<char>{file},
                       std::istreambuf_iterator<char>{}};
}

} // namespace

void test_document_file() {
    const Fixture fixture;
    SceneAsset scene;
    scene.content = crate_document(fixture);
    scene.settings.environment.exposure = 1.75F;
    scene.settings.environment.sky_model = SkyModel::Physical;
    scene.settings.environment.sky_haze = 2.5F;
    scene.settings.environment.star_energy = 0.5F;
    scene.settings.environment.star_rotation = 30.0F;
    scene.settings.environment.star_axis = Vec3{0.0F, 0.6F, -0.8F};
    scene.settings.environment.clouds = Clouds{.enabled = true,
                                               .coverage = 0.7F,
                                               .density = 2.0F,
                                               .type = 0.25F,
                                               .bottom = 1200.0F,
                                               .thickness = 1800.0F,
                                               .erosion = 0.5F,
                                               .wind = Vec3{3.0F, 0.5F, -2.0F},
                                               .shadow = 0.75F,
                                               .shape_scale = 5000.0F,
                                               .extinction = 0.08F,
                                               .shadow_extent = 2048.0F};
    scene.settings.environment.atmosphere =
        Atmosphere{.planet_radius = 3390000.0F,
                   .height = 60000.0F,
                   .rayleigh = Color{4.0F, 2.0F, 1.0F},
                   .rayleigh_height = 11000.0F,
                   .mie_height = 2000.0F,
                   .mie_anisotropy = 0.7F,
                   .ozone = 0.0F};
    scene.settings.environment.auto_exposure.key = 0.12F;
    scene.settings.environment.exposure_mode = ExposureMode::Auto;
    scene.settings.environment.auto_exposure = AutoExposure{0.5F, 12.0F, 3.0F};
    scene.settings.destruction.minimum_impact_speed = 4.5F;
    scene.settings.starting_camera = scene.content.entities.front().id;

    PrefabInstanceRecord instance{};
    instance.id = generate_guid();
    instance.name = "Crate copy";
    instance.transform.origin = Vec3{2.0F, 0.0F, 0.0F};
    instance.prefab = AssetReference{generate_guid(), "prefabs/crate.prefab"};
    instance.overrides.push_back(
        PropertyOverride{scene.content.entities.front().id,
                         scene.content.entities.front().components.front().id,
                         "object", make_string("lid")});
    scene.content.instances.push_back(instance);

    const std::string text = write_scene_text(scene);
    const SceneAsset parsed = read_scene_text(text);
    VOXEL_CHECK(parsed.content == scene.content);
    VOXEL_CHECK(parsed.settings == scene.settings);
    VOXEL_CHECK(write_scene_text(parsed) == text);

    PrefabAsset prefab;
    prefab.content = crate_document(fixture);
    const std::string prefab_text = write_prefab_text(prefab);
    VOXEL_CHECK(read_prefab_text(prefab_text).content == prefab.content);
    VOXEL_CHECK(throws<std::runtime_error>(
        [&prefab_text] { static_cast<void>(read_scene_text(prefab_text)); }));

    std::string wrong_version = text;
    const std::size_t marker = wrong_version.find("\"format_version\": 1");
    VOXEL_CHECK(marker != std::string::npos);
    wrong_version.replace(marker, std::string{"\"format_version\": 1"}.size(),
                          "\"format_version\": 2");
    VOXEL_CHECK(throws<std::runtime_error>([&wrong_version] {
        static_cast<void>(read_scene_text(wrong_version));
    }));

    SceneAsset unknown;
    EntityRecord holder = make_entity("Holder");
    ComponentRecord opaque;
    opaque.id = generate_guid();
    opaque.type = "game.unavailable";
    opaque.schema_version = 7;
    opaque.set("speed", make_float(2.5F));
    opaque.set("target", make_entity_ref(EntityReference{{}, holder.id}));
    opaque.set("tags", make_array({make_string("a"), make_string("b")}));
    holder.components.push_back(std::move(opaque));
    unknown.content.entities.push_back(std::move(holder));
    VOXEL_CHECK(read_scene_text(write_scene_text(unknown)).content ==
                unknown.content);

    const std::filesystem::path path = scratch("warehouse.scene");
    std::error_code failed;
    std::filesystem::remove(path, failed);
    std::filesystem::remove(asset_meta_path(path), failed);

    const Guid identity = save_scene(scene, path);
    VOXEL_CHECK(identity.valid());
    VOXEL_CHECK(std::filesystem::exists(asset_meta_path(path), failed));
    const SceneAsset loaded = load_scene(path);
    VOXEL_CHECK(loaded.id == identity);
    VOXEL_CHECK(loaded.content == scene.content);

    SceneAsset again = loaded;
    again.settings.environment.exposure = 2.0F;
    const std::filesystem::path backups = scratch("backups");
    VOXEL_CHECK(save_scene(again, path, backups) == identity);
    VOXEL_CHECK(
        std::filesystem::exists(backups / "warehouse.scene.previous", failed));
    VOXEL_CHECK(load_scene(path).settings.environment.exposure == 2.0F);

    bool leftover = false;
    for (const std::filesystem::directory_entry& entry :
         std::filesystem::directory_iterator{path.parent_path(), failed}) {
        leftover = leftover || entry.path().extension() == ".tmp";
    }
    VOXEL_CHECK(!leftover);

    const std::string on_disk = read_all(path);
    VOXEL_CHECK(on_disk == write_scene_text(again));
    VOXEL_CHECK(!on_disk.empty() && on_disk.back() == '\n');

    SceneAsset every;
    for (const ComponentTypeDescriptor& type : fixture.registry.types()) {
        EntityRecord entity = make_entity(type.label);
        if (type.key == component_keys::voxel_body) {
            entity.components.push_back(fixture.model_component());
        }
        entity.components.push_back(make_component(type));
        every.content.entities.push_back(std::move(entity));
    }
    VOXEL_CHECK(every.content.entities.size() ==
                fixture.registry.types().size());
    const SceneAsset every_parsed = read_scene_text(write_scene_text(every));
    VOXEL_CHECK(every_parsed.content == every.content);
    VOXEL_CHECK(
        !has_errors(validate_document(every_parsed.content, fixture.registry)));

    SceneAsset stale = every;
    stale.content.entities.front().components.front().schema_version = 99;
    VOXEL_CHECK(has_errors(validate_document(stale.content, fixture.registry)));

    const std::filesystem::path blocked = scratch("blocked");
    std::error_code blocked_failure;
    std::filesystem::create_directories(blocked, blocked_failure);
    VOXEL_CHECK(throws<std::runtime_error>(
        [&scene, &blocked] { static_cast<void>(save_scene(scene, blocked)); }));
    VOXEL_CHECK(std::filesystem::is_directory(blocked, blocked_failure));
    VOXEL_CHECK(load_scene(path).settings.environment.exposure == 2.0F);
}

} // namespace voxel::test
