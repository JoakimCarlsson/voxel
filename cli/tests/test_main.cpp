#include "tests/check.hpp"

#include <cstdio>

namespace voxel::cli::test {
void test_value();
void test_writer_shapes();
void test_address();
void test_help();
void test_usage_errors();
void test_project_info();
void test_scene_reads();
void test_registry_reads();
void test_asset_reads();
void test_animation_clips();
void test_animation_component();
void test_particle_effects();
void test_audio_assets();
void test_audio_scene_validation();
void test_audio_asset_formats();
void test_audio_component_dry_run();
void test_project_validate();
void test_entity_structure();
void test_entity_transform();
void test_component_edits();
void test_dry_run();
void test_scene_and_asset_edits();
void test_reimport();
void test_project_lock();
void test_batch_apply();
void test_prefab_round_trip();
void test_instance_revert();
void test_document_diff();
void test_revision_diff();
void test_launch_failures();
void test_sessions();
void test_attached_session();
void test_behavior_recipes();
void test_behavior_with_recipes();
void test_behavior_with_audio_recipe();
void test_behavior_rejects_unknown_recipe();
} // namespace voxel::cli::test

int main() {
    voxel::cli::test::test_value();
    voxel::cli::test::test_writer_shapes();
    voxel::cli::test::test_address();
    voxel::cli::test::test_help();
    voxel::cli::test::test_usage_errors();
    voxel::cli::test::test_project_info();
    voxel::cli::test::test_scene_reads();
    voxel::cli::test::test_registry_reads();
    voxel::cli::test::test_asset_reads();
    voxel::cli::test::test_project_validate();
    voxel::cli::test::test_animation_clips();
    voxel::cli::test::test_animation_component();
    voxel::cli::test::test_particle_effects();
    voxel::cli::test::test_audio_assets();
    voxel::cli::test::test_audio_scene_validation();
    voxel::cli::test::test_audio_asset_formats();
    voxel::cli::test::test_audio_component_dry_run();
    voxel::cli::test::test_entity_structure();
    voxel::cli::test::test_entity_transform();
    voxel::cli::test::test_component_edits();
    voxel::cli::test::test_dry_run();
    voxel::cli::test::test_scene_and_asset_edits();
    voxel::cli::test::test_reimport();
    voxel::cli::test::test_project_lock();
    voxel::cli::test::test_batch_apply();
    voxel::cli::test::test_prefab_round_trip();
    voxel::cli::test::test_instance_revert();
    voxel::cli::test::test_document_diff();
    voxel::cli::test::test_revision_diff();
    voxel::cli::test::test_launch_failures();
    voxel::cli::test::test_sessions();
    voxel::cli::test::test_attached_session();
    voxel::cli::test::test_behavior_recipes();
    voxel::cli::test::test_behavior_with_recipes();
    voxel::cli::test::test_behavior_with_audio_recipe();
    voxel::cli::test::test_behavior_rejects_unknown_recipe();
    const int failed = voxel::cli::test::failures();
    if (failed == 0) {
        std::puts("All CLI tests passed");
    } else {
        std::fprintf(stderr, "%d CLI check(s) failed\n", failed);
    }
    return failed;
}
