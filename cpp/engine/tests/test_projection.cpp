#include "tests/check.hpp"

#include <voxel/projection.hpp>

namespace voxel::test {

void test_projection() {
    const ClipRange clip{1.0F, 100.0F};
    const Projection perspective = Projection::perspective(90.0F, 2.0F, clip);
    VOXEL_CHECK(!perspective.is_orthographic());
    VOXEL_CHECK(approx(perspective.z_near(), 1.0F));
    VOXEL_CHECK(approx(perspective.z_far(), 100.0F, 1e-2F));
    VOXEL_CHECK(approx(perspective.aspect(), 2.0F));
    VOXEL_CHECK(approx(perspective.fov_y_degrees(), 90.0F, 1e-3F));
    VOXEL_CHECK(approx(perspective.viewport_half_extents(), Vec2{2.0F, 1.0F}));

    const Vec3 on_near = perspective.xform(Vec3{0.0F, 0.0F, -1.0F});
    const Vec3 on_far = perspective.xform(Vec3{0.0F, 0.0F, -100.0F});
    VOXEL_CHECK(approx(on_near.z, -1.0F));
    VOXEL_CHECK(approx(on_far.z, 1.0F));
    const Vec3 corner = perspective.xform(Vec3{2.0F, 1.0F, -1.0F});
    VOXEL_CHECK(approx(corner.x, 1.0F));
    VOXEL_CHECK(approx(corner.y, 1.0F));

    const Projection unprojected = perspective.inverse();
    VOXEL_CHECK(
        approx(unprojected.xform(corner), Vec3{2.0F, 1.0F, -1.0F}, 1e-3F));

    const Projection ortho = Projection::orthographic(4.0F, 2.0F, clip);
    VOXEL_CHECK(ortho.is_orthographic());
    VOXEL_CHECK(approx(ortho.z_near(), 1.0F));
    VOXEL_CHECK(approx(ortho.z_far(), 100.0F));
    VOXEL_CHECK(approx(ortho.aspect(), 2.0F));
    VOXEL_CHECK(approx(ortho.fov_y_degrees(), 0.0F));
    VOXEL_CHECK(approx(ortho.viewport_half_extents(), Vec2{4.0F, 2.0F}));
    VOXEL_CHECK(
        approx(ortho.xform(Vec3{4.0F, 2.0F, -1.0F}), Vec3{1.0F, 1.0F, -1.0F}));
    VOXEL_CHECK(approx(ortho.xform(Vec3{0.0F, 0.0F, -100.0F}).z, 1.0F));

    const Projection product = perspective * Projection{};
    VOXEL_CHECK(approx(product.xform(corner), perspective.xform(corner)));
}

} // namespace voxel::test
