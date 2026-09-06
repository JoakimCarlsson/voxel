#include "tests/check.hpp"

#include <voxel/math.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] bool approx_basis(const Basis& a, const Basis& b,
                                float tolerance = 1e-4F) noexcept {
    return approx(a.x, b.x, tolerance) && approx(a.y, b.y, tolerance) &&
           approx(a.z, b.z, tolerance);
}

[[nodiscard]] bool approx_quat(Quat a, Quat b,
                               float tolerance = 1e-4F) noexcept {
    return approx(a.x, b.x, tolerance) && approx(a.y, b.y, tolerance) &&
           approx(a.z, b.z, tolerance) && approx(a.w, b.w, tolerance);
}

void test_basis_algebra() {
    const Basis a{{1.0F, 2.0F, 3.0F}, {0.0F, 1.0F, 4.0F}, {5.0F, 6.0F, 0.0F}};
    const Basis inv = inverse(a);
    VOXEL_CHECK(approx_basis(a * inv, Basis{}));
    VOXEL_CHECK(approx_basis(inv * a, Basis{}));
    VOXEL_CHECK(approx(determinant(a), 1.0F));

    const Basis rotation = basis_from_quat(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F)));
    VOXEL_CHECK(approx_basis(inverse(rotation), transposed(rotation)));

    VOXEL_CHECK(approx(scaled_identity(3.0F) * Vec3{1.0F, 2.0F, 3.0F},
                       Vec3{3.0F, 6.0F, 9.0F}));
    const Basis d = outer(Vec3{1.0F, 2.0F, 3.0F}, Vec3{4.0F, 5.0F, 6.0F});
    VOXEL_CHECK(approx(d.x, Vec3{4.0F, 8.0F, 12.0F}));
    VOXEL_CHECK(approx(d.y, Vec3{5.0F, 10.0F, 15.0F}));
    VOXEL_CHECK(approx(d.z, Vec3{6.0F, 12.0F, 18.0F}));
    VOXEL_CHECK(approx_basis((a + a) * 0.5F, a));
    VOXEL_CHECK(approx_basis(a - a, Basis{} * 0.0F));
    VOXEL_CHECK(approx_basis(inverse(Basis{} * 0.0F), Basis{}));
}

void test_quaternions() {
    const Quat identity{};
    VOXEL_CHECK(approx(rotate(identity, Vec3{1.0F, 2.0F, 3.0F}),
                       Vec3{1.0F, 2.0F, 3.0F}));

    const Quat quarter =
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F));
    VOXEL_CHECK(approx(rotate(quarter, Vec3{1.0F, 0.0F, 0.0F}),
                       Vec3{0.0F, 0.0F, -1.0F}));
    VOXEL_CHECK(approx(rotate(conjugate(quarter), Vec3{0.0F, 0.0F, -1.0F}),
                       Vec3{1.0F, 0.0F, 0.0F}));

    const Basis basis = basis_from_quat(quarter);
    VOXEL_CHECK(approx(basis * Vec3{1.0F, 0.0F, 0.0F},
                       rotate(quarter, Vec3{1.0F, 0.0F, 0.0F})));
    const Quat back = quat_from_basis(basis);
    VOXEL_CHECK(approx_quat(back, quarter) ||
                approx_quat(back, Quat{-quarter.x, -quarter.y, -quarter.z,
                                       -quarter.w}));

    const Quat tilt =
        quat_from_axis_angle(Vec3{1.0F, 1.0F, 0.0F}, radians(200.0F));
    const Basis tilt_basis = basis_from_quat(tilt);
    const Quat tilt_back = quat_from_basis(tilt_basis);
    VOXEL_CHECK(approx_basis(basis_from_quat(tilt_back), tilt_basis));
    const Vec3 v{0.3F, -0.7F, 1.1F};
    VOXEL_CHECK(approx(rotate(tilt, v), tilt_basis * v));
    VOXEL_CHECK(approx(length(rotate(tilt, v)), length(v)));

    const Quat composed = quarter * quarter;
    VOXEL_CHECK(approx(rotate(composed, Vec3{1.0F, 0.0F, 0.0F}),
                       Vec3{-1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(dot(normalize(Quat{1.0F, 2.0F, 3.0F, 4.0F}),
                           normalize(Quat{1.0F, 2.0F, 3.0F, 4.0F})),
                       1.0F));
    VOXEL_CHECK(normalize(Quat{0.0F, 0.0F, 0.0F, 0.0F}) == Quat{});

    const Vec3 omega{0.0F, 0.0F, 0.02F};
    const Quat integrated = integrate_rotation(identity, omega);
    const Quat expected =
        quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, length(omega));
    VOXEL_CHECK(approx_quat(integrated, expected, 1e-5F));
    VOXEL_CHECK(approx(dot(integrated, integrated), 1.0F));
}

void test_transforms_and_aabb() {
    const Transform a{basis_from_quat(quat_from_axis_angle(
                          Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F))),
                      Vec3{1.0F, 0.0F, 0.0F}};
    const Transform b{Basis{}, Vec3{0.0F, 0.0F, 2.0F}};
    const Transform ab = a * b;
    VOXEL_CHECK(approx(transform_point(ab, Vec3{}),
                       transform_point(a, transform_point(b, Vec3{}))));
    VOXEL_CHECK(approx(transform_point(ab, Vec3{}), Vec3{3.0F, 0.0F, 0.0F}));

    const Aabb box{Vec3{0.0F, 0.0F, 0.0F}, Vec3{1.0F, 2.0F, 3.0F}};
    const Aabb other{Vec3{0.5F, 0.5F, 0.5F}, Vec3{4.0F, 4.0F, 4.0F}};
    const Aabb apart{Vec3{2.0F, 0.0F, 0.0F}, Vec3{3.0F, 1.0F, 1.0F}};
    VOXEL_CHECK(overlaps(box, other));
    VOXEL_CHECK(!overlaps(box, apart));
    VOXEL_CHECK(contains(grow(box, 0.5F), box));
    VOXEL_CHECK(!contains(box, other));
    const Aabb merged = merge(box, apart);
    VOXEL_CHECK(approx(merged.min, Vec3{0.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(merged.max, Vec3{3.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(approx(surface_area(box), 22.0F));
    VOXEL_CHECK(approx(center(box), Vec3{0.5F, 1.0F, 1.5F}));
    VOXEL_CHECK(approx(abs(Vec3{-1.0F, 2.0F, -3.0F}), Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(approx(min(Vec3{1.0F, 5.0F, 3.0F}, Vec3{2.0F, 4.0F, 3.0F}),
                       Vec3{1.0F, 4.0F, 3.0F}));
    VOXEL_CHECK(approx(max(Vec3{1.0F, 5.0F, 3.0F}, Vec3{2.0F, 4.0F, 3.0F}),
                       Vec3{2.0F, 5.0F, 3.0F}));
}

} // namespace

void test_physics_math() {
    test_basis_algebra();
    test_quaternions();
    test_transforms_and_aabb();
}

} // namespace voxel::test
