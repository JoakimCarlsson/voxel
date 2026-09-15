#include "command/address.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <voxel/document_file.hpp>

namespace voxel::cli::test {

void test_prefab_round_trip() {
    const TempProject project;
    const std::string light =
        "scenes/main.scene#" + to_string(project.sample().light);

    const Execution made =
        project.run({"prefab", "new", "prefabs/light.prefab", "--from", light});
    VOXEL_CHECK(made.result.ok());
    VOXEL_CHECK(number_at(made.result.value, "entities") == 1);
    VOXEL_CHECK(!text_at(made.result.value, "asset").empty());

    const Execution placed =
        project.run({"entity", "create", "scenes/main.scene", "--asset",
                     "prefabs/light.prefab", "--name", "Placed light"});
    VOXEL_CHECK(placed.result.ok());
    const std::string instance = text_at(placed.result.value, "address");
    Address parsed;
    VOXEL_CHECK(parse_address(instance, parsed));

    PrefabAsset source =
        load_prefab(project.root() / "prefabs" / "light.prefab");
    VOXEL_CHECK(source.content.entities.size() == 1);
    const Guid inner = source.content.entities.front().id;
    const ComponentRecord* component =
        source.content.entities.front().find_component("voxel.point_light");
    VOXEL_CHECK(component != nullptr);

    const std::string target = instance + "@" + to_string(inner);
    const Execution overridden = project.run(
        {"instance", "override", target, "voxel.point_light.range=12"});
    VOXEL_CHECK(overridden.result.ok());
    SceneAsset scene = load_scene(project.scene_path());
    const PrefabInstanceRecord* record =
        find_instance(scene.content, parsed.entity);
    VOXEL_CHECK(record != nullptr && record->overrides.size() == 1);

    const Execution shown = project.run({"scene", "show", instance});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(text_at(shown.result.value, "kind") == "instance");
    VOXEL_CHECK(count_at(shown.result.value, "overrides") == 1);

    const Execution unknown = project.run(
        {"instance", "override", target, "voxel.point_light.nope=1"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.error_key() == "unknown_property");

    const Execution applied = project.run({"prefab", "apply", instance});
    VOXEL_CHECK(applied.result.ok());
    source = load_prefab(project.root() / "prefabs" / "light.prefab");
    VOXEL_CHECK(property_float(*source.content.entities.front().find_component(
                                   "voxel.point_light"),
                               "range") == 12.0F);
    scene = load_scene(project.scene_path());
    VOXEL_CHECK(find_instance(scene.content, parsed.entity)->overrides.empty());

    const Execution unpacked = project.run({"prefab", "unpack", instance});
    VOXEL_CHECK(unpacked.result.ok());
    scene = load_scene(project.scene_path());
    VOXEL_CHECK(scene.content.instances.empty());
    VOXEL_CHECK(scene.content.entities.size() == 4);

    const Execution again = project.run({"prefab", "unpack", instance});
    VOXEL_CHECK(!again.result.ok());
    VOXEL_CHECK(again.result.error_key() == "unknown_entity");

    const Execution clash =
        project.run({"prefab", "new", "prefabs/light.prefab"});
    VOXEL_CHECK(!clash.result.ok());
    VOXEL_CHECK(clash.result.error_key() == "already_exists");

    const Execution validated = project.run({"validate"});
    VOXEL_CHECK(validated.result.ok());
}

void test_instance_revert() {
    const TempProject project;
    const std::string light =
        "scenes/main.scene#" + to_string(project.sample().light);
    VOXEL_CHECK(
        project.run({"prefab", "new", "prefabs/light.prefab", "--from", light})
            .result.ok());
    const Execution placed =
        project.run({"entity", "create", "scenes/main.scene", "--asset",
                     "prefabs/light.prefab"});
    VOXEL_CHECK(placed.result.ok());
    const std::string instance = text_at(placed.result.value, "address");
    const PrefabAsset source =
        load_prefab(project.root() / "prefabs" / "light.prefab");
    const std::string target =
        instance + "@" + to_string(source.content.entities.front().id);

    VOXEL_CHECK(
        project
            .run({"instance", "override", target, "voxel.point_light.range=12"})
            .result.ok());
    const Execution reverted =
        project.run({"instance", "revert", target, "voxel.point_light.range"});
    VOXEL_CHECK(reverted.result.ok());
    Address parsed;
    VOXEL_CHECK(parse_address(instance, parsed));
    VOXEL_CHECK(
        find_instance(load_scene(project.scene_path()).content, parsed.entity)
            ->overrides.empty());

    const Execution nothing =
        project.run({"instance", "revert", target, "voxel.point_light.range"});
    VOXEL_CHECK(!nothing.result.ok());
    VOXEL_CHECK(nothing.result.error_key() == "no_such_override");

    VOXEL_CHECK(
        project
            .run({"instance", "override", target, "voxel.point_light.range=12"})
            .result.ok());
    const Execution all = project.run({"instance", "revert", instance});
    VOXEL_CHECK(all.result.ok());
    VOXEL_CHECK(number_at(all.result.value, "reverted") == 1);
    VOXEL_CHECK(
        find_instance(load_scene(project.scene_path()).content, parsed.entity)
            ->overrides.empty());
}

} // namespace voxel::cli::test
