#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <fstream>
#include <voxel/document_file.hpp>

namespace voxel::cli::test {
namespace {

void write_batch(const std::filesystem::path& path, const std::string& text) {
    std::ofstream stream{path, std::ios::binary | std::ios::trunc};
    stream << text;
}

} // namespace

void test_batch_apply() {
    const TempProject project;
    const std::string light =
        "scenes/main.scene#" + to_string(project.sample().light);
    const std::string child =
        "scenes/main.scene#" + to_string(project.sample().child);

    const std::filesystem::path batch = project.root() / "edits.txt";
    write_batch(batch, "# a batch\n"
                       "entity rename " +
                           child + " \"Second child\"\n" + "component set " +
                           light + " voxel.point_light.range=7.5\n");

    const Execution dry = project.run({"apply", "edits.txt", "--dry-run"});
    VOXEL_CHECK(dry.result.ok());
    VOXEL_CHECK(flag_at(dry.result.value, "dry_run"));
    VOXEL_CHECK(count_at(dry.result.value, "would_apply") == 2);
    VOXEL_CHECK(load_scene(project.scene_path()).content.entities.size() == 3);
    VOXEL_CHECK(node_name(load_scene(project.scene_path()).content,
                          project.sample().child) == "Child");

    const Execution applied = project.run({"apply", "edits.txt"});
    VOXEL_CHECK(applied.result.ok());
    VOXEL_CHECK(number_at(applied.result.value, "commands") == 2);
    const SceneAsset saved = load_scene(project.scene_path());
    VOXEL_CHECK(node_name(saved.content, project.sample().child) ==
                "Second child");
    VOXEL_CHECK(
        property_float(*find_entity(saved.content, project.sample().light)
                            ->find_component("voxel.point_light"),
                       "range") == 7.5F);

    write_batch(batch, "entity rename " + child + " \"Third child\"\n" +
                           "component set " + light +
                           " voxel.point_light.range=9000\n");
    const Execution refused = project.run({"apply", "edits.txt"});
    VOXEL_CHECK(!refused.result.ok());
    VOXEL_CHECK(refused.result.code() == ExitCode::Validation);
    VOXEL_CHECK(contains(refused.result.error_message(), "line 2"));
    VOXEL_CHECK(node_name(load_scene(project.scene_path()).content,
                          project.sample().child) == "Second child");

    write_batch(batch, "apply edits.txt\n");
    const Execution nested = project.run({"apply", "edits.txt"});
    VOXEL_CHECK(!nested.result.ok());
    VOXEL_CHECK(nested.result.error_key() == "nested_apply");

    const Execution missing = project.run({"apply", "nothing.txt"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.error_key() == "no_such_file");
}

} // namespace voxel::cli::test
