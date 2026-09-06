#include "physics/body_access.hpp"
#include "physics/mass_properties.hpp"
#include "tests/check.hpp"

#include <array>
#include <stdexcept>
#include <voxel/rigid_body.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] bool approx_basis(const Basis& a, const Basis& b,
                                float tolerance) noexcept {
    return approx(a.x, b.x, tolerance) && approx(a.y, b.y, tolerance) &&
           approx(a.z, b.z, tolerance);
}

void test_unit_cube() {
    const std::array<BoxShape, 1> shapes{BoxShape{}};
    const MassProperties props = compute_mass_properties(shapes);
    VOXEL_CHECK(props.valid);
    VOXEL_CHECK(approx(props.mass, 1000.0F, 1e-2F));
    VOXEL_CHECK(approx(props.center, Vec3{}));
    const float expected = 1000.0F / 6.0F;
    VOXEL_CHECK(approx_basis(props.inertia, scaled_identity(expected), 1e-2F));
    VOXEL_CHECK(approx(props.min_extent, 0.5F));
    VOXEL_CHECK(approx(props.max_extent, Vec3{0.5F, 0.5F, 0.5F}));
}

void test_two_offset_cubes() {
    std::array<BoxShape, 2> shapes{};
    shapes[0].transform.origin = Vec3{-1.0F, 0.0F, 0.0F};
    shapes[1].transform.origin = Vec3{1.0F, 0.0F, 0.0F};
    const MassProperties props = compute_mass_properties(shapes);
    VOXEL_CHECK(approx(props.mass, 2000.0F, 1e-2F));
    VOXEL_CHECK(approx(props.center, Vec3{}));
    const float own = 1000.0F / 6.0F;
    const Basis expected{{2.0F * own, 0.0F, 0.0F},
                         {0.0F, 2.0F * own + 2000.0F, 0.0F},
                         {0.0F, 0.0F, 2.0F * own + 2000.0F}};
    VOXEL_CHECK(approx_basis(props.inertia, expected, 1e-1F));
    VOXEL_CHECK(approx(props.max_extent, Vec3{1.5F, 0.5F, 0.5F}));
}

void test_rotated_shape() {
    std::array<BoxShape, 1> shapes{};
    shapes[0].half_extents = Vec3{1.0F, 0.25F, 0.5F};
    const Quat rotation =
        quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(90.0F));
    shapes[0].transform.basis = basis_from_quat(rotation);
    const MassProperties props = compute_mass_properties(shapes);
    const Basis local = box_inertia(props.mass, shapes[0].half_extents);
    const Basis r = shapes[0].transform.basis;
    VOXEL_CHECK(approx_basis(props.inertia, r * local * transposed(r), 1e-1F));
    VOXEL_CHECK(approx(props.inertia.x.x, local.y.y, 1e-1F));
    VOXEL_CHECK(approx(props.inertia.y.y, local.x.x, 1e-1F));
    VOXEL_CHECK(approx(props.max_extent, Vec3{0.25F, 1.0F, 0.5F}, 1e-4F));
}

void test_weighted_center() {
    std::array<BoxShape, 2> shapes{};
    shapes[0].transform.origin = Vec3{0.0F, 0.0F, 0.0F};
    shapes[1].transform.origin = Vec3{3.0F, 0.0F, 0.0F};
    shapes[1].material.density = 3000.0F;
    const MassProperties props = compute_mass_properties(shapes);
    VOXEL_CHECK(approx(props.mass, 4000.0F, 1e-1F));
    VOXEL_CHECK(approx(props.center, Vec3{2.25F, 0.0F, 0.0F}, 1e-3F));
}

void test_empty_and_zero_density() {
    const MassProperties none = compute_mass_properties({});
    VOXEL_CHECK(!none.valid);
    VOXEL_CHECK(approx(none.mass, 1.0F));
    VOXEL_CHECK(approx_basis(none.inertia, Basis{}, 1e-6F));

    std::array<BoxShape, 1> weightless{};
    weightless[0].material.density = 0.0F;
    const MassProperties zero = compute_mass_properties(weightless);
    VOXEL_CHECK(!zero.valid);
    VOXEL_CHECK(approx(zero.mass, 1.0F));
}

void test_rigid_body_mass() {
    RigidBody body;
    VOXEL_CHECK(approx(body.mass(), 1.0F));
    body.add_box(BoxShape{});
    PhysicsWorldAccess::refresh_mass_properties(body);
    VOXEL_CHECK(approx(body.mass(), 1000.0F, 1e-2F));
    VOXEL_CHECK(approx(body.inverse_mass(), 0.001F, 1e-6F));
    VOXEL_CHECK(approx(body.inertia().x.x, 1000.0F / 6.0F, 1e-2F));
    VOXEL_CHECK(
        approx(body.inverse_inertia_world().x.x, 6.0F / 1000.0F, 1e-6F));

    body.set_mass(10.0F);
    PhysicsWorldAccess::refresh_mass_properties(body);
    VOXEL_CHECK(approx(body.mass(), 10.0F));
    VOXEL_CHECK(approx(body.inertia().x.x, 10.0F / 6.0F, 1e-4F));
    VOXEL_CHECK(
        throws<std::invalid_argument>([&body] { body.set_mass(0.0F); }));

    body.reset_mass_properties();
    PhysicsWorldAccess::refresh_mass_properties(body);
    VOXEL_CHECK(approx(body.mass(), 1000.0F, 1e-2F));

    body.set_rotation(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(45.0F)));
    VOXEL_CHECK(approx_basis(body.inverse_inertia_world(),
                             scaled_identity(6.0F / 1000.0F), 1e-6F));

    body.clear_shapes();
    BoxShape offset{};
    offset.transform.origin = Vec3{0.0F, 2.0F, 0.0F};
    body.add_box(offset);
    body.set_position(Vec3{1.0F, 0.0F, 0.0F});
    PhysicsWorldAccess::refresh_mass_properties(body);
    VOXEL_CHECK(approx(body.center_of_mass(), Vec3{0.0F, 2.0F, 0.0F}));
    VOXEL_CHECK(
        approx(body.world_center_of_mass(), Vec3{1.0F, 2.0F, 0.0F}, 1e-3F));

    VOXEL_CHECK(
        throws<std::out_of_range>([&body] { static_cast<void>(body.box(5)); }));
    VOXEL_CHECK(throws<std::out_of_range>([&body] { body.remove_shape(5); }));
    body.remove_shape(0);
    VOXEL_CHECK(body.shape_count() == 0);
}

void test_shape_clamping() {
    RigidBody body;
    BoxShape tiny{};
    tiny.half_extents = Vec3{0.0F, -1.0F, 0.0005F};
    body.add_box(tiny);
    VOXEL_CHECK(approx(
        body.box(0).half_extents,
        Vec3{min_box_half_extent, min_box_half_extent, min_box_half_extent}));
}

} // namespace

void test_mass_properties() {
    test_unit_cube();
    test_two_offset_cubes();
    test_rotated_shape();
    test_weighted_center();
    test_empty_and_zero_density();
    test_rigid_body_mass();
    test_shape_clamping();
}

} // namespace voxel::test
