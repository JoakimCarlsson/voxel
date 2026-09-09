#include "tests/check.hpp"

#include <string>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] Transform translation(Vec3 origin) {
    Transform result{};
    result.origin = origin;
    return result;
}

[[nodiscard]] std::vector<EntityHandle>
build_chain(Scene& scene, std::size_t depth, Vec3 step) {
    std::vector<EntityHandle> chain;
    chain.reserve(depth);
    EntityHandle parent{};
    for (std::size_t i = 0; i < depth; ++i) {
        parent = scene.create_entity(
            {"Link" + std::to_string(i), translation(step), parent});
        chain.push_back(parent);
    }
    return chain;
}

void test_cached_global_matches_local_product() {
    Scene scene;
    constexpr std::size_t depth = 8;
    const Vec3 step{1.0F, 2.0F, -0.5F};
    const std::vector<EntityHandle> chain = build_chain(scene, depth, step);
    for (std::size_t i = 0; i < depth; ++i) {
        const auto scale = static_cast<float>(i + 1);
        VOXEL_CHECK(approx(scene.entity_global_transform(chain[i]).origin,
                           step * scale));
    }

    const Transform rotated{
        basis_from_quat(quat_from_axis_angle(world_up, radians(90.0F))),
        Vec3{3.0F, 0.0F, 0.0F}};
    scene.set_entity_transform(chain[0], rotated);
    Transform expected = rotated;
    for (std::size_t i = 1; i < depth; ++i) {
        expected = expected * translation(step);
        VOXEL_CHECK(approx(scene.entity_global_transform(chain[i]).origin,
                           expected.origin));
        VOXEL_CHECK(approx(scene.entity_global_transform(chain[i]).basis.x,
                           expected.basis.x));
    }
}

void test_moving_a_parent_reaches_every_consumer() {
    Scene scene;
    const EntityHandle root = scene.create_entity({"Root"});
    const EntityHandle middle =
        scene.create_entity({"Middle", translation({1.0F, 0.0F, 0.0F}), root});
    const EntityHandle leaf =
        scene.create_entity({"Leaf", translation({0.0F, 1.0F, 0.0F}), middle});
    const CameraHandle camera = scene.create_camera(leaf);
    const PointLightHandle light = scene.create_point_light(leaf);
    const VoxelGridHandle grid =
        scene.create_voxel_grid(leaf, GridDims{1, 1, 1});
    const StaticBodyHandle fixed = scene.create_static_body(leaf);

    scene.set_entity_transform(root, translation({10.0F, 0.0F, 0.0F}));
    const Vec3 expected{11.0F, 1.0F, 0.0F};
    VOXEL_CHECK(approx(scene.entity_global_transform(leaf).origin, expected));
    VOXEL_CHECK(approx(scene.camera(camera).position(), expected));
    VOXEL_CHECK(approx(scene.point_light(light).position(), expected));
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), expected));
    VOXEL_CHECK(approx(scene.static_body(fixed).transform().origin, expected));

    scene.set_entity_transform(middle, translation({0.0F, 0.0F, 4.0F}));
    const Vec3 moved{10.0F, 1.0F, 4.0F};
    VOXEL_CHECK(approx(scene.camera(camera).position(), moved));
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), moved));
    VOXEL_CHECK(approx(scene.static_body(fixed).transform().origin, moved));
}

void test_unchanged_hierarchy_resolves_once() {
    Scene scene;
    constexpr std::size_t depth = 16;
    const std::vector<EntityHandle> chain =
        build_chain(scene, depth, Vec3{0.0F, 0.5F, 0.0F});
    static_cast<void>(scene.create_voxel_grid(chain.back(), GridDims{1, 1, 1}));
    scene.resolve_transforms();

    scene.set_entity_transform(chain.front(), translation({2.0F, 0.0F, 0.0F}));
    scene.resolve_transforms();
    const TransformStats moved = scene.transform_stats();
    VOXEL_CHECK(moved.dirty == 1);
    VOXEL_CHECK(moved.invalidated == depth);
    VOXEL_CHECK(moved.resolved == depth);
    VOXEL_CHECK(moved.synchronized == depth);

    scene.resolve_transforms();
    const TransformStats settled = scene.transform_stats();
    VOXEL_CHECK(settled.dirty == 0);
    VOXEL_CHECK(settled.invalidated == 0);
    VOXEL_CHECK(settled.resolved == 0);
    VOXEL_CHECK(settled.synchronized == 0);

    for (const EntityHandle link : chain) {
        static_cast<void>(scene.entity_global_transform(link));
    }
    scene.resolve_transforms();
    VOXEL_CHECK(scene.transform_stats().resolved == 0);
}

void test_deferred_resolution_is_order_independent() {
    Scene scene;
    const EntityHandle root = scene.create_entity({"Root"});
    const EntityHandle left =
        scene.create_entity({"Left", translation({-1.0F, 0.0F, 0.0F}), root});
    const EntityHandle right =
        scene.create_entity({"Right", translation({1.0F, 0.0F, 0.0F}), root});
    const EntityHandle tip =
        scene.create_entity({"Tip", translation({0.0F, 2.0F, 0.0F}), right});

    scene.set_entity_transform(tip, translation({0.0F, 3.0F, 0.0F}));
    scene.set_entity_transform(root, translation({5.0F, 0.0F, 0.0F}));
    scene.set_entity_transform(left, translation({-2.0F, 0.0F, 0.0F}));
    scene.resolve_transforms();
    const Vec3 first_left = scene.entity_global_transform(left).origin;
    const Vec3 first_tip = scene.entity_global_transform(tip).origin;

    scene.set_entity_transform(left, translation({-2.0F, 0.0F, 0.0F}));
    scene.set_entity_transform(root, translation({5.0F, 0.0F, 0.0F}));
    scene.set_entity_transform(tip, translation({0.0F, 3.0F, 0.0F}));
    scene.resolve_transforms();
    VOXEL_CHECK(approx(scene.entity_global_transform(left).origin, first_left));
    VOXEL_CHECK(approx(scene.entity_global_transform(tip).origin, first_tip));
    VOXEL_CHECK(approx(first_left, Vec3{3.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(first_tip, Vec3{6.0F, 3.0F, 0.0F}));
}

void test_reparenting_keeps_cached_semantics() {
    Scene scene;
    const EntityHandle root =
        scene.create_entity({"Root", translation({4.0F, 0.0F, 0.0F})});
    const EntityHandle other =
        scene.create_entity({"Other", translation({0.0F, 0.0F, 7.0F})});
    const EntityHandle child =
        scene.create_entity({"Child", translation({1.0F, 1.0F, 0.0F}), root});
    const VoxelGridHandle grid =
        scene.create_voxel_grid(child, GridDims{1, 1, 1});

    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{5.0F, 1.0F, 0.0F}));
    scene.reparent_entity(child, other, true);
    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{5.0F, 1.0F, 0.0F}));
    VOXEL_CHECK(approx(scene.entity(child).transform().origin,
                       Vec3{5.0F, 1.0F, -7.0F}));
    VOXEL_CHECK(
        approx(scene.voxel_grid(grid).origin(), Vec3{5.0F, 1.0F, 0.0F}));

    scene.reparent_entity(child, root, false);
    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{9.0F, 1.0F, -7.0F}));
    VOXEL_CHECK(
        approx(scene.voxel_grid(grid).origin(), Vec3{9.0F, 1.0F, -7.0F}));

    scene.set_entity_transform(other, translation({0.0F, 0.0F, 100.0F}));
    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{9.0F, 1.0F, -7.0F}));
}

[[nodiscard]] VoxelBodyHandle drop_cube(Scene& scene, Vec3 center) {
    constexpr std::uint32_t side = 4;
    const float half =
        0.5F * static_cast<float>(side) * VoxelGrid::voxel_size_meters;
    const EntityHandle entity = scene.create_entity(
        {"Cube", translation(center - Vec3{half, half, half})});
    const VoxelBodyHandle body = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{
            GridDims{side, side, side}, {}, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    const MaterialId material = material_band_first(MaterialType::HardMetal);
    grid.set_material(material, default_material(material));
    grid.fill({{0, 0, 0}, {side - 1, side - 1, side - 1}}, material);
    return body;
}

void test_interpolation_moves_only_render_poses() {
    Scene scene;
    const VoxelBodyHandle body = drop_cube(scene, Vec3{0.0F, 5.0F, 0.0F});
    const VoxelGridHandle grid = scene.voxel_body_grid(body);
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);
    scene.set_transform_interpolation(false);
    scene.step_physics();
    scene.step_physics();

    const Transform simulated = scene.rigid_body(rigid).transform();
    scene.resolve_transforms();
    scene.apply_transform_interpolation(0.5F);
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), simulated.origin));
    VOXEL_CHECK(scene.transform_stats().interpolated == 0);

    scene.set_transform_interpolation(true);
    scene.step_physics();
    const Transform current = scene.rigid_body(rigid).transform();
    scene.resolve_transforms();

    scene.apply_transform_interpolation(1.0F);
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), current.origin));
    VOXEL_CHECK(scene.transform_stats().interpolated == 1);

    scene.apply_transform_interpolation(0.0F);
    const Vec3 lagging = scene.voxel_grid(grid).origin();
    VOXEL_CHECK(lagging.y > current.origin.y);

    scene.apply_transform_interpolation(0.5F);
    const Vec3 middle = scene.voxel_grid(grid).origin();
    VOXEL_CHECK(approx(middle, lerp(lagging, current.origin, 0.5F)));

    VOXEL_CHECK(
        approx(scene.rigid_body(rigid).transform().origin, current.origin));
    VOXEL_CHECK(approx(
        scene.entity_global_transform(scene.voxel_body_entity(body)).origin,
        current.origin));

    const RayCastQuery query{Vec3{0.0F, current.origin.y + 3.0F, 0.0F},
                             Vec3{0.0F, -6.0F, 0.0F}};
    const auto hit = scene.ray_cast(query);
    VOXEL_CHECK(hit.has_value());
    if (hit.has_value()) {
        VOXEL_CHECK(hit->physics.rigid_body == rigid);
        VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), middle));
    }

    scene.set_transform_interpolation(false);
    scene.apply_transform_interpolation(0.5F);
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), current.origin));
}

void test_interpolation_follows_children() {
    Scene scene;
    const VoxelBodyHandle body = drop_cube(scene, Vec3{0.0F, 5.0F, 0.0F});
    const EntityHandle owner = scene.voxel_body_entity(body);
    const EntityHandle attachment = scene.create_entity(
        {"Attachment", translation({0.0F, 1.0F, 0.0F}), owner});
    const PointLightHandle light = scene.create_point_light(attachment);
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);

    scene.step_physics();
    scene.step_physics();
    scene.resolve_transforms();
    const Transform current = scene.rigid_body(rigid).transform();

    scene.apply_transform_interpolation(1.0F);
    VOXEL_CHECK(approx(scene.point_light(light).position(),
                       current.origin + Vec3{0.0F, 1.0F, 0.0F}));

    scene.apply_transform_interpolation(0.0F);
    VOXEL_CHECK(scene.point_light(light).position().y >
                current.origin.y + 1.0F);
}

void test_physics_writeback_counts_and_drags_children() {
    Scene scene;
    const VoxelBodyHandle body = drop_cube(scene, Vec3{0.0F, 5.0F, 0.0F});
    const EntityHandle owner = scene.voxel_body_entity(body);
    const EntityHandle mount =
        scene.create_entity({"Mount", translation({0.0F, 0.5F, 0.0F}), owner});
    const VoxelGridHandle carried =
        scene.create_voxel_grid(mount, GridDims{1, 1, 1});
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);
    scene.set_transform_interpolation(false);
    scene.resolve_transforms();

    scene.step_physics();
    scene.resolve_transforms();
    const TransformStats stepped = scene.transform_stats();
    VOXEL_CHECK(stepped.invalidated >= 2);
    VOXEL_CHECK(stepped.synchronized >= 2);
    VOXEL_CHECK(stepped.dirty == 0);

    const Transform simulated = scene.rigid_body(rigid).transform();
    VOXEL_CHECK(simulated.origin.y < 5.0F);
    VOXEL_CHECK(approx(scene.voxel_grid(carried).origin(),
                       simulated.origin + Vec3{0.0F, 0.5F, 0.0F}));
    VOXEL_CHECK(approx(scene.entity_global_transform(mount).origin,
                       simulated.origin + Vec3{0.0F, 0.5F, 0.0F}));

    scene.resolve_transforms();
    const TransformStats settled = scene.transform_stats();
    VOXEL_CHECK(settled.invalidated == 0);
    VOXEL_CHECK(settled.resolved == 0);
    VOXEL_CHECK(settled.synchronized == 0);
}

void test_slerp_and_pose_interpolation() {
    const Quat start = quat_from_axis_angle(world_up, 0.0F);
    const Quat end = quat_from_axis_angle(world_up, radians(90.0F));
    const Quat half = slerp(start, end, 0.5F);
    VOXEL_CHECK(approx(std::sqrt(dot(half, half)), 1.0F));
    const Vec3 rotated = rotate(half, Vec3{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(rotated, Vec3{0.70710678F, 0.0F, -0.70710678F}));
    VOXEL_CHECK(approx(rotate(slerp(start, end, 0.0F), Vec3{1.0F, 0.0F, 0.0F}),
                       Vec3{1.0F, 0.0F, 0.0F}));

    const Pose from{Vec3{0.0F, 0.0F, 0.0F}, start};
    const Pose to{Vec3{2.0F, 4.0F, 6.0F}, end};
    const Pose mid = interpolate(from, to, 0.25F);
    VOXEL_CHECK(approx(mid.position, Vec3{0.5F, 1.0F, 1.5F}));
    VOXEL_CHECK(approx(to_transform(mid).origin, mid.position));
    VOXEL_CHECK(approx(to_transform(from).basis.x, Vec3{1.0F, 0.0F, 0.0F}));
}

} // namespace

void test_entity_transforms() {
    test_cached_global_matches_local_product();
    test_moving_a_parent_reaches_every_consumer();
    test_unchanged_hierarchy_resolves_once();
    test_deferred_resolution_is_order_independent();
    test_reparenting_keeps_cached_semantics();
    test_interpolation_moves_only_render_poses();
    test_interpolation_follows_children();
    test_physics_writeback_counts_and_drags_children();
    test_slerp_and_pose_interpolation();
}

} // namespace voxel::test
