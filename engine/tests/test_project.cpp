#include "tests/check.hpp"

#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>
#include <system_error>
#include <voxel/project.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] std::filesystem::path scratch_root() {
    std::error_code failure;
    const std::filesystem::path root =
        std::filesystem::temp_directory_path(failure) / "voxel_project_test";
    std::filesystem::remove_all(root, failure);
    std::filesystem::create_directories(root, failure);
    return root;
}
} // namespace

void test_project() {
    const std::filesystem::path root = scratch_root();
    std::error_code failure;

    VOXEL_CHECK(project_settings_path(root).filename() == "project.voxel");
    VOXEL_CHECK(project_state_directory(root).filename() == ".voxel-editor");
    VOXEL_CHECK(project_state_path(root).filename() == "state.ini");
    VOXEL_CHECK(!is_project(root));

    ProjectSettings settings;
    settings.name = "Demo";
    settings.asset_root = "assets";
    settings.game_executable = "build/demo.exe";
    settings.game_arguments = "--windowed";
    VOXEL_CHECK(save_project(root, settings));
    VOXEL_CHECK(is_project(root));

    const ProjectSettings loaded = load_project(root);
    VOXEL_CHECK(loaded.name == "Demo");
    VOXEL_CHECK(loaded.asset_root.generic_string() == "assets");
    VOXEL_CHECK(loaded.game_executable.generic_string() == "build/demo.exe");
    VOXEL_CHECK(loaded.game_arguments == "--windowed");

    VOXEL_CHECK(project_binary(root, loaded) ==
                std::filesystem::absolute(root / "build/demo.exe"));
    VOXEL_CHECK(project_binary(root, ProjectSettings{}).empty());

    ensure_project_state_directory(root);
    VOXEL_CHECK(
        std::filesystem::exists(project_state_directory(root), failure));
    VOXEL_CHECK(std::filesystem::exists(
        project_state_directory(root) / ".gitignore", failure));

    const ProjectSettings missing = load_project(root / "nowhere");
    VOXEL_CHECK(missing.name == "nowhere");

    const ProjectResult built =
        build_project(root / "nowhere", ProjectOutput{});
    VOXEL_CHECK(!built.ok);
    VOXEL_CHECK(!built.message.empty());

    const ProjectResult created = create_project(root / "made");
    VOXEL_CHECK(created.ok);
    VOXEL_CHECK(is_project(root / "made"));
    VOXEL_CHECK(
        std::filesystem::exists(root / "made" / "CMakeLists.txt", failure));
    VOXEL_CHECK(
        std::filesystem::exists(root / "made" / "src" / "main.cpp", failure));
    VOXEL_CHECK(std::filesystem::exists(root / "made" / "vox", failure));
    VOXEL_CHECK(std::filesystem::exists(root / "made" / "scenes", failure));
    VOXEL_CHECK(!load_project(root / "made").game_executable.empty());

    std::ifstream source{root / "made" / "src" / "main.cpp"};
    const std::string player{std::istreambuf_iterator<char>{source},
                             std::istreambuf_iterator<char>{}};
    VOXEL_CHECK(!player.empty());
    VOXEL_CHECK(player.find("run_tooling") == std::string::npos);
    VOXEL_CHECK(player.find("parse_run_options") == std::string::npos);
    VOXEL_CHECK(player.find("add_behavior") != std::string::npos);
    VOXEL_CHECK(player.find("export_game_schema") != std::string::npos);
    VOXEL_CHECK(player.find("--voxel-export-schema") != std::string::npos);
    VOXEL_CHECK(std::filesystem::exists(root / "made" / "scenes" / "main.scene",
                                        failure));
    VOXEL_CHECK(load_project(root / "made").startup_scene ==
                std::filesystem::path{"scenes/main.scene"});
    VOXEL_CHECK(!project_schema_path(root / "made", load_project(root / "made"))
                     .empty());
    VOXEL_CHECK(project_build_steps(root / "made", load_project(root / "made"))
                    .size() == 3);
    VOXEL_CHECK(player.find("create_camera") == std::string::npos);
    VOXEL_CHECK(player.find("create_directional_light") == std::string::npos);
    VOXEL_CHECK(player.find("Environment") == std::string::npos);
    VOXEL_CHECK(player.find("bind_key") == std::string::npos);
    VOXEL_CHECK(player.find("configure_input") == std::string::npos);
    VOXEL_CHECK(player.find("look_at_from") == std::string::npos);

    VOXEL_CHECK(behavior_class_name("door opener") == "DoorOpener");
    VOXEL_CHECK(behavior_class_name("DoorOpener") == "DoorOpener");
    VOXEL_CHECK(behavior_class_name("spinner") == "Spinner");
    VOXEL_CHECK(behavior_class_name("2fast") == "B2fast");
    VOXEL_CHECK(behavior_file_stem("Door Opener") == "door_opener");
    VOXEL_CHECK(behavior_file_stem("DoorOpener") == "door_opener");
    VOXEL_CHECK(behavior_type_key("Door Opener") == "game.door_opener");

    BehaviorRequest request;
    request.name = "Door Opener";
    request.type_key = behavior_type_key(request.name);
    const std::string generated = behavior_source(request);
    VOXEL_CHECK(!generated.empty());
    VOXEL_CHECK(generated.find('@') == std::string::npos);
    VOXEL_CHECK(generated.find("class DoorOpener final") != std::string::npos);
    VOXEL_CHECK(generated.find("game.door_opener") != std::string::npos);
    VOXEL_CHECK(generated.find("BehaviorRegistrar") != std::string::npos);
    VOXEL_CHECK(generated.find("\"Door Opener\"") != std::string::npos);

    const BehaviorScaffold scaffold =
        add_project_behavior(root / "made", request);
    VOXEL_CHECK(scaffold.ok);
    VOXEL_CHECK(scaffold.message == "src/door_opener.cpp");
    VOXEL_CHECK(std::filesystem::exists(scaffold.source, failure));
    VOXEL_CHECK(!add_project_behavior(root / "made", request).ok);
    VOXEL_CHECK(!add_project_behavior(root / "nowhere", request).ok);

    BehaviorRequest unnamed;
    unnamed.name = "   ";
    VOXEL_CHECK(!add_project_behavior(root / "made", unnamed).ok);

    std::ifstream lists{root / "made" / "CMakeLists.txt"};
    const std::string cmake{std::istreambuf_iterator<char>{lists},
                            std::istreambuf_iterator<char>{}};
    VOXEL_CHECK(cmake.find("VOXEL_GAME_SOURCES") != std::string::npos);
    VOXEL_CHECK(cmake.find("CONFIGURE_DEPENDS") != std::string::npos);
    VOXEL_CHECK(cmake.find("src/main.cpp") == std::string::npos);

    std::filesystem::remove_all(root, failure);
}
} // namespace voxel::test
