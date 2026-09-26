#include "tests/check.hpp"

#include <cstdio>

namespace voxel::editor::test {
void test_document_edit();
void test_hierarchy_operations();
void test_component_operations();
void test_workflow();
void test_history();
void test_selection();
void test_document();
void test_document_list();
void test_picking();
void test_editor_camera();
void test_search();
void test_settings();
void test_console_log();
void test_launcher_arguments();
void test_game_view();
void test_session_server();
void test_reload_document();
void test_animation_editor();
void test_animation_timeline();
void test_audio_editor();
void test_particle_editor();
void test_ui_layout();
void test_ui_letterbox();
void test_ui_snapping();
void test_ui_layout_record();
void test_ui_creation_parent();
void test_ui_drag_rule();
void test_ui_guides();
} // namespace voxel::editor::test

int main() {
    voxel::editor::test::test_document_edit();
    voxel::editor::test::test_hierarchy_operations();
    voxel::editor::test::test_component_operations();
    voxel::editor::test::test_workflow();
    voxel::editor::test::test_history();
    voxel::editor::test::test_selection();
    voxel::editor::test::test_document();
    voxel::editor::test::test_document_list();
    voxel::editor::test::test_picking();
    voxel::editor::test::test_editor_camera();
    voxel::editor::test::test_search();
    voxel::editor::test::test_settings();
    voxel::editor::test::test_console_log();
    voxel::editor::test::test_launcher_arguments();
    voxel::editor::test::test_game_view();
    voxel::editor::test::test_session_server();
    voxel::editor::test::test_reload_document();
    voxel::editor::test::test_animation_editor();
    voxel::editor::test::test_animation_timeline();
    voxel::editor::test::test_audio_editor();
    voxel::editor::test::test_particle_editor();
    voxel::editor::test::test_ui_layout();
    voxel::editor::test::test_ui_letterbox();
    voxel::editor::test::test_ui_snapping();
    voxel::editor::test::test_ui_layout_record();
    voxel::editor::test::test_ui_creation_parent();
    voxel::editor::test::test_ui_drag_rule();
    voxel::editor::test::test_ui_guides();
    const int failed = voxel::editor::test::failures();
    if (failed == 0) {
        std::puts("All editor tests passed");
    } else {
        std::fprintf(stderr, "%d editor check(s) failed\n", failed);
    }
    return failed;
}
