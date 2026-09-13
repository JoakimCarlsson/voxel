#include "app/console_log.hpp"
#include "run/game_launcher.hpp"
#include "tests/check.hpp"

namespace voxel::editor::test {

void test_launcher_arguments() {
    VOXEL_CHECK(split_arguments("").empty());
    VOXEL_CHECK(split_arguments("   ").empty());

    const std::vector<std::string> simple = split_arguments("--a --b 3");
    VOXEL_CHECK(simple.size() == 3);
    VOXEL_CHECK(simple[0] == "--a");
    VOXEL_CHECK(simple[2] == "3");

    const std::vector<std::string> quoted =
        split_arguments("--scene \"my scenes/level.prefab\" --windowed");
    VOXEL_CHECK(quoted.size() == 3);
    VOXEL_CHECK(quoted[1] == "my scenes/level.prefab");
    VOXEL_CHECK(quoted[2] == "--windowed");

    const std::vector<std::string> tabbed = split_arguments("a\tb");
    VOXEL_CHECK(tabbed.size() == 2);

    GameLauncher launcher;
    VOXEL_CHECK(!launcher.running());
    ConsoleLog console;
    LaunchRequest empty;
    VOXEL_CHECK(!launcher.launch(empty, console));
    VOXEL_CHECK(console.error_count() == 1);

    LaunchRequest missing;
    missing.executable = "definitely/not/here.exe";
    VOXEL_CHECK(!launcher.launch(missing, console));
    VOXEL_CHECK(console.error_count() == 2);
    VOXEL_CHECK(!launcher.running());
    launcher.stop(console);
    launcher.poll(console);
}

} // namespace voxel::editor::test
