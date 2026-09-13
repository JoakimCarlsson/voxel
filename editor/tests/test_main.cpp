#include "tests/check.hpp"

#include <cstdio>

namespace voxel::editor::test {
void test_prefab_edit();
void test_node_clipboard();
void test_history();
void test_selection();
void test_document();
void test_document_list();
void test_node_index();
void test_picking();
void test_editor_camera();
void test_search();
void test_settings();
void test_console_log();
void test_launcher_arguments();
} // namespace voxel::editor::test

int main() {
    voxel::editor::test::test_prefab_edit();
    voxel::editor::test::test_node_clipboard();
    voxel::editor::test::test_history();
    voxel::editor::test::test_selection();
    voxel::editor::test::test_document();
    voxel::editor::test::test_document_list();
    voxel::editor::test::test_node_index();
    voxel::editor::test::test_picking();
    voxel::editor::test::test_editor_camera();
    voxel::editor::test::test_search();
    voxel::editor::test::test_settings();
    voxel::editor::test::test_console_log();
    voxel::editor::test::test_launcher_arguments();
    const int failed = voxel::editor::test::failures();
    if (failed == 0) {
        std::puts("All editor tests passed");
    } else {
        std::fprintf(stderr, "%d editor check(s) failed\n", failed);
    }
    return failed;
}
