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
    const int failed = voxel::cli::test::failures();
    if (failed == 0) {
        std::puts("All CLI tests passed");
    } else {
        std::fprintf(stderr, "%d CLI check(s) failed\n", failed);
    }
    return failed;
}
