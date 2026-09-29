#include "command/address.hpp"
#include "ops/lock.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <fstream>
#include <voxel/asset_meta.hpp>
#include <voxel/document_file.hpp>

namespace voxel::cli::test {
namespace {

[[nodiscard]] std::string address_of(const TempProject& project, Guid node) {
    return "scenes/main.scene#" + to_string(node);
}

[[nodiscard]] SceneAsset on_disk(const TempProject& project) {
    return load_scene(project.scene_path());
}

} // namespace

void test_entity_structure() {
    const TempProject project;
    const std::string root = address_of(project, project.sample().parent);

    const Execution made =
        project.run({"entity", "create", "scenes/main.scene", "--parent", root,
                     "--type", "voxel.point_light", "--name", "Fill light"});
    VOXEL_CHECK(made.result.ok());
    VOXEL_CHECK(text_at(made.result.value, "name") == "Fill light");
    VOXEL_CHECK(text_at(made.result.value, "command") == "Create Entity");
    const std::string created = text_at(made.result.value, "address");
    VOXEL_CHECK(contains(created, "scenes/main.scene#"));

    Address parsed;
    VOXEL_CHECK(parse_address(created, parsed));
    SceneAsset saved = on_disk(project);
    VOXEL_CHECK(saved.content.entities.size() == 4);
    const EntityRecord* record = find_entity(saved.content, parsed.entity);
    VOXEL_CHECK(record != nullptr);
    VOXEL_CHECK(record != nullptr && record->name == "Fill light");
    VOXEL_CHECK(record != nullptr &&
                record->find_component("voxel.point_light") != nullptr);

    const Execution renamed =
        project.run({"entity", "rename", created, "Rim light"});
    VOXEL_CHECK(renamed.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(node_name(saved.content, parsed.entity) == "Rim light");

    const Execution reparented =
        project.run({"entity", "reparent", created, "--parent", ""});
    VOXEL_CHECK(reparented.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(!node_parent(saved.content, parsed.entity).valid());

    const Execution reordered =
        project.run({"entity", "reorder", created, "0"});
    VOXEL_CHECK(reordered.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(node_sibling_index(saved.content, parsed.entity) == 0);

    const Execution removed = project.run({"entity", "delete", created});
    VOXEL_CHECK(removed.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(saved.content.entities.size() == 3);
    VOXEL_CHECK(!has_node(saved.content, parsed.entity));

    const Execution cycle = project.run(
        {"entity", "reparent", address_of(project, project.sample().parent),
         "--parent", address_of(project, project.sample().child)});
    VOXEL_CHECK(!cycle.result.ok());
    VOXEL_CHECK(cycle.result.error_key() == "cycle");

    const Execution unknown_type = project.run(
        {"entity", "create", "scenes/main.scene", "--type", "game.nothing"});
    VOXEL_CHECK(!unknown_type.result.ok());
    VOXEL_CHECK(unknown_type.result.error_key() == "unknown_component_type");
    VOXEL_CHECK(unknown_type.result.code() == ExitCode::Validation);
}

void test_entity_transform() {
    const TempProject project;
    const std::string child = address_of(project, project.sample().child);

    const Execution read = project.run({"entity", "transform", child});
    VOXEL_CHECK(read.result.ok());
    VOXEL_CHECK(read.result.value.find("transform") != nullptr);

    const Execution moved =
        project.run({"entity", "transform", child, "--position", "1,2,3",
                     "--scale", "2,2,2"});
    VOXEL_CHECK(moved.result.ok());
    const SceneAsset saved = on_disk(project);
    const Transform placed =
        node_transform(saved.content, project.sample().child);
    VOXEL_CHECK(placed.origin.x == 1.0F);
    VOXEL_CHECK(placed.origin.y == 2.0F);
    VOXEL_CHECK(placed.origin.z == 3.0F);
    VOXEL_CHECK(length(placed.basis.x) > 1.9F);

    const Execution wrong =
        project.run({"entity", "transform", child, "--position", "nope"});
    VOXEL_CHECK(!wrong.result.ok());
    VOXEL_CHECK(wrong.result.error_key() == "bad_vector");
}

void test_component_edits() {
    const TempProject project;
    const std::string light = address_of(project, project.sample().light);
    const std::string child = address_of(project, project.sample().child);

    const Execution added =
        project.run({"component", "add", child, "voxel.camera"});
    VOXEL_CHECK(added.result.ok());
    VOXEL_CHECK(!text_at(added.result.value, "component").empty());
    SceneAsset saved = on_disk(project);
    VOXEL_CHECK(find_entity(saved.content, project.sample().child)
                    ->find_component("voxel.camera") != nullptr);

    const Execution set =
        project.run({"component", "set", light, "voxel.point_light.range=6.0"});
    VOXEL_CHECK(set.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(
        property_float(*find_entity(saved.content, project.sample().light)
                            ->find_component("voxel.point_light"),
                       "range") == 6.0F);

    const Execution out_of_range = project.run(
        {"component", "set", light, "voxel.point_light.range=5000"});
    VOXEL_CHECK(!out_of_range.result.ok());
    VOXEL_CHECK(out_of_range.result.error_key() == "property_out_of_range");
    VOXEL_CHECK(out_of_range.result.code() == ExitCode::Validation);
    VOXEL_CHECK(out_of_range.result.failure.has_value() &&
                out_of_range.result.failure->property ==
                    "voxel.point_light.range");

    const Execution unknown_property =
        project.run({"component", "set", light, "voxel.point_light.nothing=1"});
    VOXEL_CHECK(!unknown_property.result.ok());
    VOXEL_CHECK(unknown_property.result.error_key() == "unknown_property");

    const Execution bad_assignment =
        project.run({"component", "set", light, "nonsense"});
    VOXEL_CHECK(!bad_assignment.result.ok());
    VOXEL_CHECK(bad_assignment.result.error_key() == "bad_assignment");

    const Execution reset =
        project.run({"component", "reset", light, "voxel.point_light"});
    VOXEL_CHECK(reset.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(
        property_float(*find_entity(saved.content, project.sample().light)
                            ->find_component("voxel.point_light"),
                       "range") != 6.0F);

    const Execution gone =
        project.run({"component", "remove", light, "voxel.point_light"});
    VOXEL_CHECK(gone.result.ok());
    saved = on_disk(project);
    VOXEL_CHECK(find_entity(saved.content, project.sample().light)
                    ->find_component("voxel.point_light") == nullptr);

    const Execution missing =
        project.run({"component", "remove", light, "voxel.point_light"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.error_key() == "no_such_component");
}

void test_dry_run() {
    const TempProject project;
    const std::string light = address_of(project, project.sample().light);
    const Execution set =
        project.run({"component", "set", light, "voxel.point_light.range=6.0",
                     "--dry-run"});
    VOXEL_CHECK(set.result.ok());
    VOXEL_CHECK(flag_at(set.result.value, "dry_run"));
    VOXEL_CHECK(text_at(set.result.value, "command") == "Set Property");
    const SceneAsset saved = on_disk(project);
    VOXEL_CHECK(
        property_float(*find_entity(saved.content, project.sample().light)
                            ->find_component("voxel.point_light"),
                       "range") != 6.0F);

    const Execution removed =
        project.run({"entity", "delete", light, "--dry-run"});
    VOXEL_CHECK(removed.result.ok());
    VOXEL_CHECK(flag_at(removed.result.value, "dry_run"));
    VOXEL_CHECK(on_disk(project).content.entities.size() == 3);
}

void test_scene_and_asset_edits() {
    const TempProject project;

    const Execution made = project.run({"scene", "new", "scenes/second.scene"});
    VOXEL_CHECK(made.result.ok());
    VOXEL_CHECK(!text_at(made.result.value, "asset").empty());

    const Execution folder = project.run({"asset", "folder", "levels"});
    VOXEL_CHECK(folder.result.ok());

    const Execution moved = project.run(
        {"asset", "move", "scenes/second.scene", "levels/second.scene"});
    VOXEL_CHECK(moved.result.ok());
    std::error_code problem;
    VOXEL_CHECK(std::filesystem::exists(
        project.root() / "levels" / "second.scene", problem));
    VOXEL_CHECK(std::filesystem::exists(
        project.root() / "levels" / "second.scene.meta", problem));
    VOXEL_CHECK(!std::filesystem::exists(
        project.root() / "scenes" / "second.scene", problem));

    const Execution clash = project.run(
        {"asset", "move", "levels/second.scene", "levels/second.scene"});
    VOXEL_CHECK(!clash.result.ok());
    VOXEL_CHECK(clash.result.error_key() == "already_exists");

    const Execution gone =
        project.run({"asset", "remove", "levels/second.scene"});
    VOXEL_CHECK(gone.result.ok());
    VOXEL_CHECK(!std::filesystem::exists(
        project.root() / "levels" / "second.scene.meta", problem));

    const Execution settings = project.run(
        {"scene", "settings", "scenes/main.scene", "environment.exposure=1.5",
         "environment.tonemapper=linear"});
    VOXEL_CHECK(settings.result.ok());
    const SceneAsset saved = load_scene(project.scene_path());
    VOXEL_CHECK(saved.settings.environment.exposure == 1.5F);
    VOXEL_CHECK(saved.settings.environment.tonemapper == Tonemapper::Linear);

    const Execution unknown = project.run(
        {"scene", "settings", "scenes/main.scene", "environment.nope=1"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.error_key() == "unknown_setting");
}

void test_reimport() {
    const TempProject project;
    const std::filesystem::path model = project.root() / "vox" / "block.vox";
    std::ofstream stream{model, std::ios::binary | std::ios::trunc};
    stream << "not really a model";
    stream.close();

    const Execution planned = project.run({"asset", "reimport", "--dry-run"});
    VOXEL_CHECK(planned.result.ok());
    VOXEL_CHECK(count_at(planned.result.value, "imported") == 1);
    std::error_code problem;
    VOXEL_CHECK(!std::filesystem::exists(asset_meta_path(model), problem));

    const Execution imported = project.run({"asset", "reimport"});
    VOXEL_CHECK(imported.result.ok());
    VOXEL_CHECK(count_at(imported.result.value, "imported") == 1);
    VOXEL_CHECK(std::filesystem::exists(asset_meta_path(model), problem));

    const Execution listed = project.run({"asset", "list", "--kind", "vox"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.items().size() == 1);

    const Execution again = project.run({"asset", "reimport"});
    VOXEL_CHECK(again.result.ok());
    VOXEL_CHECK(count_at(again.result.value, "imported") == 0);
}

void test_project_lock() {
    const TempProject project;
    ProjectLock held;
    VOXEL_CHECK(!held.acquire(project.root()).has_value());

    std::ofstream stream{project_lock_path(project.root()),
                         std::ios::binary | std::ios::trunc};
    stream << "2147483646";
    stream.close();

    ProjectLock second;
    const std::optional<Failure> stolen = second.acquire(project.root());
    VOXEL_CHECK(!stolen.has_value());
    VOXEL_CHECK(second.held());

    std::ofstream alive{project_lock_path(project.root()),
                        std::ios::binary | std::ios::trunc};
    alive << std::to_string(current_process_id() + 0);
    alive.close();
    VOXEL_CHECK(process_alive(current_process_id()));
    VOXEL_CHECK(!process_alive(0));
}

} // namespace voxel::cli::test
