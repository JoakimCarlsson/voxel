#include "tests/check.hpp"

#include <cstdio>

namespace voxel::test {
void test_input();
void test_ui_layout();
void test_ui_theme();
void test_ui_input();
void test_ui_document();
void test_math();
void test_projection();
void test_ray_cast();
void test_shape_cast();
void test_image();
void test_material();
void test_voxel_grid();
void test_vox_model();
void test_entity_document();
void test_sibling_order();
void test_document_file();
void test_asset_meta();
void test_audio_authoring();
void test_audio_clip();
void test_audio_mixer();
void test_animation();
void test_audio_resource();
void test_audio_spatial();
void test_audio_stream();
void test_audio_world();
void test_audio_zone();
void test_scene_audio();
void test_scene_realization();
void test_prefab_instances();
void test_scene_runtime();
void test_scene_events();
void test_game_schema();
void test_project();
void test_project_tree();
void test_voxel_destruction();
void test_camera();
void test_frame_stats();
void test_scene();
void test_scene_changes();
void test_entity_components();
void test_entity_active_groups();
void test_entity_transforms();
void test_light();
void test_grid_table();
void test_voxel_constants();
void test_physics_math();
void test_mass_properties();
void test_broad_phase();
void test_debug_lines();
void test_physics_debug();
void test_scene_debug();
void test_box_collision();
void test_physics_world();
} // namespace voxel::test

int main() {
    voxel::test::test_input();
    voxel::test::test_math();
    voxel::test::test_projection();
    voxel::test::test_ray_cast();
    voxel::test::test_shape_cast();
    voxel::test::test_image();
    voxel::test::test_material();
    voxel::test::test_voxel_grid();
    voxel::test::test_vox_model();
    voxel::test::test_entity_document();
    voxel::test::test_sibling_order();
    voxel::test::test_document_file();
    voxel::test::test_asset_meta();
    voxel::test::test_audio_clip();
    voxel::test::test_animation();
    voxel::test::test_audio_resource();
    voxel::test::test_audio_spatial();
    voxel::test::test_audio_zone();
    voxel::test::test_audio_stream();
    voxel::test::test_audio_mixer();
    voxel::test::test_audio_world();
    voxel::test::test_scene_audio();
    voxel::test::test_audio_authoring();
    voxel::test::test_scene_realization();
    voxel::test::test_prefab_instances();
    voxel::test::test_scene_runtime();
    voxel::test::test_scene_events();
    voxel::test::test_game_schema();
    voxel::test::test_project();
    voxel::test::test_voxel_destruction();
    voxel::test::test_camera();
    voxel::test::test_frame_stats();
    voxel::test::test_scene();
    voxel::test::test_scene_changes();
    voxel::test::test_entity_components();
    voxel::test::test_entity_active_groups();
    voxel::test::test_entity_transforms();
    voxel::test::test_light();
    voxel::test::test_grid_table();
    voxel::test::test_voxel_constants();
    voxel::test::test_physics_math();
    voxel::test::test_mass_properties();
    voxel::test::test_broad_phase();
    voxel::test::test_debug_lines();
    voxel::test::test_physics_debug();
    voxel::test::test_scene_debug();
    voxel::test::test_box_collision();
    voxel::test::test_physics_world();
    voxel::test::test_ui_layout();
    voxel::test::test_ui_theme();
    voxel::test::test_ui_input();
    voxel::test::test_ui_document();
    const int failed = voxel::test::failures();
    if (failed == 0) {
        std::puts("All engine tests passed");
    } else {
        std::fprintf(stderr, "%d engine check(s) failed\n", failed);
    }
    return failed;
}
