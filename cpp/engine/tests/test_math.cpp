#include "tests/check.hpp"

#include <voxel/math.hpp>

namespace voxel::test {

void test_math() {
    const Vec3 a{1.0F, 2.0F, 3.0F};
    const Vec3 b{4.0F, 5.0F, 6.0F};
    VOXEL_CHECK(approx(a + b, Vec3{5.0F, 7.0F, 9.0F}));
    VOXEL_CHECK(approx(b - a, Vec3{3.0F, 3.0F, 3.0F}));
    VOXEL_CHECK(approx(a * 2.0F, Vec3{2.0F, 4.0F, 6.0F}));
    VOXEL_CHECK(approx(2.0F * a, a * 2.0F));
    VOXEL_CHECK(approx(b / 2.0F, Vec3{2.0F, 2.5F, 3.0F}));
    VOXEL_CHECK(approx(dot(a, b), 32.0F));
    VOXEL_CHECK(approx(cross(Vec3{1.0F, 0.0F, 0.0F}, Vec3{0.0F, 1.0F, 0.0F}),
                       Vec3{0.0F, 0.0F, 1.0F}));
    VOXEL_CHECK(approx(length(Vec3{3.0F, 4.0F, 0.0F}), 5.0F));
    VOXEL_CHECK(
        approx(normalize(Vec3{0.0F, 0.0F, 7.0F}), Vec3{0.0F, 0.0F, 1.0F}));
    VOXEL_CHECK(approx(radians(180.0F), 3.14159265F));
    VOXEL_CHECK(approx(degrees(radians(45.0F)), 45.0F));

    const Mat4 id = identity();
    VOXEL_CHECK(approx(transform_point(id, a), a));

    Mat4 translate = identity();
    translate.m[12] = 10.0F;
    translate.m[13] = 20.0F;
    translate.m[14] = 30.0F;
    Mat4 scale = identity();
    scale.m[0] = 2.0F;
    scale.m[5] = 2.0F;
    scale.m[10] = 2.0F;
    VOXEL_CHECK(approx(transform_point(translate * scale, a),
                       Vec3{12.0F, 24.0F, 36.0F}));
    VOXEL_CHECK(approx(transform_point(scale * translate, a),
                       Vec3{22.0F, 44.0F, 66.0F}));
    VOXEL_CHECK(approx(
        transform_point(inverse(translate * scale), Vec3{12.0F, 24.0F, 36.0F}),
        a));

    const Basis basis{};
    VOXEL_CHECK(approx(basis * a, a));
    const Basis swapped{
        {0.0F, 1.0F, 0.0F}, {1.0F, 0.0F, 0.0F}, {0.0F, 0.0F, 1.0F}};
    VOXEL_CHECK(approx(swapped * a, Vec3{2.0F, 1.0F, 3.0F}));
    VOXEL_CHECK(approx(transposed(swapped).x, Vec3{0.0F, 1.0F, 0.0F}));

    const Transform view =
        looking_at(Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(view.basis.x, Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(view.basis.y, Vec3{0.0F, 1.0F, 0.0F}));
    VOXEL_CHECK(approx(view.basis.z, Vec3{0.0F, 0.0F, 1.0F}));
    VOXEL_CHECK(approx(view.origin, Vec3{0.0F, 0.0F, 5.0F}));

    const Transform tilted =
        looking_at(Vec3{3.0F, 2.0F, 3.0F}, Vec3{0.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(-tilted.basis.z, normalize(Vec3{-3.0F, -2.0F, -3.0F})));
    VOXEL_CHECK(approx(tilted.basis.x.y, 0.0F));
    VOXEL_CHECK(tilted.basis.y.y > 0.0F);
    VOXEL_CHECK(approx(cross(tilted.basis.x, tilted.basis.y), tilted.basis.z));

    const Transform inv = inverse_orthonormal(tilted);
    VOXEL_CHECK(approx(transform_point(inv, tilted.origin), Vec3{}));
    VOXEL_CHECK(approx(transform_point(inv, transform_point(tilted, a)), a));
    VOXEL_CHECK(approx(transform_point(to_mat4(tilted), a),
                       transform_point(tilted, a)));
}

} // namespace voxel::test
