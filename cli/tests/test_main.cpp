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
void test_project_validate();
void test_entity_structure();
void test_entity_transform();
void test_component_edits();
void test_dry_run();
void test_scene_and_asset_edits();
void test_project_lock();
void test_batch_apply();
void test_prefab_round_trip();
void test_instance_revert();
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
    voxel::cli::test::test_entity_structure();
    voxel::cli::test::test_entity_transform();
    voxel::cli::test::test_component_edits();
    voxel::cli::test::test_dry_run();
    voxel::cli::test::test_scene_and_asset_edits();
    voxel::cli::test::test_project_lock();
    voxel::cli::test::test_batch_apply();
    voxel::cli::test::test_prefab_round_trip();
    voxel::cli::test::test_instance_revert();
    const int failed = voxel::cli::test::failures();
    if (failed == 0) {
        std::puts("All CLI tests passed");
    } else {
        std::fprintf(stderr, "%d CLI check(s) failed\n", failed);
    }
    return failed;
}
