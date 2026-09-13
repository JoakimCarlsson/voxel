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

    VOXEL_CHECK(user_settings_path().filename() == "editor.ini");
    VOXEL_CHECK(user_layout_path().filename() == "layout.ini");
}

} // namespace voxel::editor::test
