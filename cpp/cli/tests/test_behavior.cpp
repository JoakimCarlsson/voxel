#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <fstream>
#include <sstream>

namespace voxel::cli::test {
namespace {

[[nodiscard]] std::string read(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary};
    std::ostringstream text;
    text << file.rdbuf();
    return text.str();
}

void make_buildable(const TempProject& project) {
    std::ofstream script{project.root() / "CMakeLists.txt"};
    script << "add_executable(sample\n    src/main.cpp\n)\n";
}

} // namespace

void test_behavior_recipes() {
    const TempProject project;

    const Execution listed = project.run({"behavior", "recipes"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.kind() == ValueKind::Array);
    VOXEL_CHECK(!listed.result.value.items().empty());

    bool found_ray_cast = false;
    bool found_audio = false;
    for (const Value& row : listed.result.value.items()) {
        VOXEL_CHECK(!text_at(row, "recipe").empty());
        VOXEL_CHECK(!text_at(row, "summary").empty());
        found_ray_cast = found_ray_cast || text_at(row, "recipe") == "ray-cast";
        found_audio = found_audio || text_at(row, "recipe") == "audio";
    }
    VOXEL_CHECK(found_ray_cast);
    VOXEL_CHECK(found_audio);
}

void test_behavior_with_audio_recipe() {
    const TempProject project{"behavior-audio"};
    make_buildable(project);

    const Execution made =
        project.run({"behavior", "new", "Chime", "--with", "audio"});
    VOXEL_CHECK(made.result.ok());

    const std::string source = read(text_at(made.result.value, "source"));
    VOXEL_CHECK(contains(source, "#include <voxel/audio_world.hpp>"));
    VOXEL_CHECK(contains(source, "#include <voxel/scene_audio.hpp>"));
    VOXEL_CHECK(contains(source, "voxel::AudioOneShot shot"));
    VOXEL_CHECK(contains(source, "play_one_shot(shot)"));
    VOXEL_CHECK(contains(source, "sound.key = \"sound\""));
    VOXEL_CHECK(contains(source, "audio_resource_handle"));
}

void test_behavior_with_recipes() {
    const TempProject project{"behavior-with"};
    make_buildable(project);

    const Execution made =
        project.run({"behavior", "new", "Carry", "--with", "ray-cast"});
    VOXEL_CHECK(made.result.ok());

    const std::string source = read(text_at(made.result.value, "source"));
    VOXEL_CHECK(contains(source, "#include <voxel/ray_cast.hpp>"));
    VOXEL_CHECK(contains(source, "scene().ray_cast(query)"));
    VOXEL_CHECK(contains(source, "reach.key = \"reach\""));
    VOXEL_CHECK(contains(source, "if (key == \"reach\")"));
    VOXEL_CHECK(contains(source, "class Carry final : public voxel::Behavior"));
}

void test_behavior_rejects_unknown_recipe() {
    const TempProject project{"behavior-unknown"};
    make_buildable(project);

    const Execution made =
        project.run({"behavior", "new", "Carry", "--with", "teleport"});
    VOXEL_CHECK(!made.result.ok());
    VOXEL_CHECK(made.result.error_key() == "unknown_recipe");
    VOXEL_CHECK(contains(made.result.error_message(), "ray-cast"));
}

} // namespace voxel::cli::test
