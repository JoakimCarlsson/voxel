#include "app/settings.hpp"
#include "tests/check.hpp"

#include <string>
#include <vector>

namespace voxel::editor::test {

void test_settings() {
    KeyValueFile file;
    file.set("name", "demo");
    file.set_int("count", 7);
    file.set_bool("enabled", true);
    file.set_float("scale", 1.5F);
    file.set_list("paths", std::vector<std::string>{"a/b", "c/d"});

    VOXEL_CHECK(file.get("name") == "demo");
    VOXEL_CHECK(file.get("missing", "fallback") == "fallback");
    VOXEL_CHECK(file.get_int("count", 0) == 7);
    VOXEL_CHECK(file.get_int("missing", 3) == 3);
    VOXEL_CHECK(file.get_bool("enabled", false));
    VOXEL_CHECK(!file.get_bool("missing", false));
    VOXEL_CHECK(approx(file.get_float("scale", 0.0F), 1.5F));
    VOXEL_CHECK(file.get_list("paths").size() == 2);
    VOXEL_CHECK(file.get_list("paths")[1] == "c/d");
    VOXEL_CHECK(file.get_list("missing").empty());

    KeyValueFile round_trip;
    round_trip.from_text(file.to_text());
    VOXEL_CHECK(round_trip.get("name") == "demo");
    VOXEL_CHECK(round_trip.get_list("paths").size() == 2);
    VOXEL_CHECK(round_trip.get_bool("enabled", false));

    KeyValueFile parsed;
    parsed.from_text("# a comment\n  spaced =  value  \nbroken\n\nx=1\n");
    VOXEL_CHECK(parsed.get("spaced") == "value");
    VOXEL_CHECK(parsed.get_int("x", 0) == 1);
    VOXEL_CHECK(parsed.get("broken").empty());

    UserSettings settings;
    settings.accent = AccentColor::Blue;
    settings.show_console = false;
    settings.font_size = 17.0F;
    settings.recent_projects = {"one", "two"};
    KeyValueFile written;
    settings.write(written);

    UserSettings restored;
    restored.read(written);
    VOXEL_CHECK(restored.accent == AccentColor::Blue);
    VOXEL_CHECK(!restored.show_console);
    VOXEL_CHECK(approx(restored.font_size, 17.0F));
    VOXEL_CHECK(restored.recent_projects.size() == 2);

    ProjectSettings project;
    project.name = "Demo";
    project.game_executable = "build/game.exe";
    project.game_arguments = "--windowed";
    KeyValueFile project_file;
    project.write(project_file);
    ProjectSettings project_back;
    project_back.read(project_file);
    VOXEL_CHECK(project_back.name == "Demo");
    VOXEL_CHECK(project_back.game_executable.generic_string() ==
                "build/game.exe");
    VOXEL_CHECK(project_back.game_arguments == "--windowed");

    ProjectState state;
    state.open_documents = {"a.prefab", "b.prefab"};
    state.current_document = "b.prefab";
    KeyValueFile state_file;
    state.write(state_file);
    ProjectState state_back;
    state_back.read(state_file);
    VOXEL_CHECK(state_back.open_documents.size() == 2);
    VOXEL_CHECK(state_back.current_document == "b.prefab");

    VOXEL_CHECK(project_settings_path("root").filename() == "project.voxel");
    VOXEL_CHECK(project_state_directory("root").filename() == ".voxel-editor");
    VOXEL_CHECK(project_state_path("root").filename() == "state.ini");
    VOXEL_CHECK(user_settings_path().filename() == "editor.ini");
    VOXEL_CHECK(user_layout_path().filename() == "layout.ini");
}

} // namespace voxel::editor::test
