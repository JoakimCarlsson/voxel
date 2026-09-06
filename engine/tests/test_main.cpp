#include "tests/check.hpp"

#include <cstdio>

namespace voxel::test {
void test_math();
void test_projection();
void test_voxel_grid();
void test_camera();
void test_frame_stats();
void test_scene();
void test_light();
void test_grid_table();
void test_voxel_constants();
} // namespace voxel::test

int main() {
    voxel::test::test_math();
    voxel::test::test_projection();
    voxel::test::test_voxel_grid();
    voxel::test::test_camera();
    voxel::test::test_frame_stats();
    voxel::test::test_scene();
    voxel::test::test_light();
    voxel::test::test_grid_table();
    voxel::test::test_voxel_constants();
    const int failed = voxel::test::failures();
    if (failed == 0) {
        std::puts("All engine tests passed");
    } else {
        std::fprintf(stderr, "%d engine check(s) failed\n", failed);
    }
    return failed;
}
