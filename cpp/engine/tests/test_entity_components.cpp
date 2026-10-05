#include "tests/check.hpp"

#include <stdexcept>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

void test_single_component_per_entity() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Rig"});
    const CameraHandle camera = scene.create_camera(entity);
    VOXEL_CHECK(scene.find_camera(entity) == camera);
    VOXEL_CHECK(scene.camera_entity(camera) == entity);
    VOXEL_CHECK(throws<std::invalid_argument>(
        [&scene, entity] { static_cast<void>(scene.create_camera(entity)); }));
    VOXEL_CHECK(scene.find_camera(entity) == camera);
    VOXEL_CHECK(scene.entities().size() == 1);

    const PointLightHandle light = scene.create_point_light(entity);
    VOXEL_CHECK(scene.find_point_light(entity) == light);
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_point_light(entity));
    }));
    VOXEL_CHECK(!scene.find_spot_light(entity).valid());
    VOXEL_CHECK(!scene.find_directional_light(entity).valid());

    const DirectionalLightHandle sun = scene.create_directional_light(entity);
    const SpotLightHandle spot = scene.create_spot_light(entity);
    VOXEL_CHECK(scene.find_directional_light(entity) == sun);
    VOXEL_CHECK(scene.find_spot_light(entity) == spot);
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_directional_light(entity));
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_spot_light(entity));
    }));
}

void test_duplicate_attachment_does_not_mutate() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Body"});
    const VoxelGridHandle grid =
        scene.create_voxel_grid(entity, GridDims{2, 2, 2});
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_voxel_grid(entity, GridDims{4, 4, 4}));
    }));
    VOXEL_CHECK(scene.voxel_grids().size() == 1);
    VOXEL_CHECK(scene.find_voxel_grid(entity) == grid);
    VOXEL_CHECK(scene.voxel_grid(grid).dims().x == 2);

    const StaticBodyHandle floor = scene.create_static_body(entity);
    VOXEL_CHECK(scene.find_static_body(entity) == floor);
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_rigid_body(entity));
    }));
    VOXEL_CHECK(scene.rigid_bodies().empty());
    VOXEL_CHECK(scene.static_bodies().size() == 1);
    VOXEL_CHECK(!scene.find_rigid_body(entity).valid());
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_static_body(entity));
    }));
    VOXEL_CHECK(scene.static_bodies().size() == 1);

    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_voxel_body(
            entity, VoxelBodyConfig{
                        GridDims{2, 2, 2}, {}, VoxelBodyKind::Dynamic, -1}));
    }));
    VOXEL_CHECK(scene.voxel_bodies().empty());
    VOXEL_CHECK(scene.voxel_grids().size() == 1);
    VOXEL_CHECK(scene.static_bodies().size() == 1);
    VOXEL_CHECK(scene.find_voxel_grid(entity) == grid);
    VOXEL_CHECK(scene.find_static_body(entity) == floor);
}

void test_voxel_body_owns_grid_and_physics_body() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Crate"});
    const VoxelBodyHandle body = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{GridDims{2, 2, 2}, {}, VoxelBodyKind::Dynamic, -1});
    VOXEL_CHECK(scene.find_voxel_body(entity) == body);
    VOXEL_CHECK(scene.find_voxel_grid(entity) == scene.voxel_body_grid(body));
    VOXEL_CHECK(scene.find_rigid_body(entity) ==
                scene.voxel_body_rigid_body(body));
    VOXEL_CHECK(!scene.find_static_body(entity).valid());
    VOXEL_CHECK(scene.voxel_body_entity(body) == entity);
    VOXEL_CHECK(scene.rigid_body_entity(scene.find_rigid_body(entity)) ==
                entity);
    VOXEL_CHECK(scene.voxel_grid_entity(scene.find_voxel_grid(entity)) ==
                entity);

    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_voxel_grid(entity, GridDims{2, 2, 2}));
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_rigid_body(entity));
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_static_body(entity));
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&scene, entity] {
        static_cast<void>(scene.create_voxel_body(
            entity,
            VoxelBodyConfig{GridDims{2, 2, 2}, {}, VoxelBodyKind::Static, -1}));
    }));
    VOXEL_CHECK(scene.voxel_bodies().size() == 1);
    VOXEL_CHECK(scene.voxel_grids().size() == 1);
    VOXEL_CHECK(scene.rigid_bodies().size() == 1);

    const VoxelGridHandle grid = scene.voxel_body_grid(body);
    scene.destroy_voxel_grid(grid);
    VOXEL_CHECK(!scene.has_voxel_body(body));
    VOXEL_CHECK(!scene.has_voxel_grid(grid));
    VOXEL_CHECK(scene.rigid_bodies().empty());
    VOXEL_CHECK(scene.has_entity(entity));
    VOXEL_CHECK(!scene.find_voxel_body(entity).valid());
    VOXEL_CHECK(!scene.find_voxel_grid(entity).valid());
    VOXEL_CHECK(!scene.find_rigid_body(entity).valid());

    const VoxelBodyHandle replacement = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{GridDims{1, 1, 1}, {}, VoxelBodyKind::Static, -1});
    VOXEL_CHECK(scene.find_voxel_body(entity) == replacement);
    VOXEL_CHECK(scene.find_static_body(entity) ==
                scene.voxel_body_static_body(replacement));
    VOXEL_CHECK(!scene.find_rigid_body(entity).valid());

    scene.destroy_static_body(scene.voxel_body_static_body(replacement));
    VOXEL_CHECK(!scene.has_voxel_body(replacement));
    VOXEL_CHECK(scene.static_bodies().empty());
    VOXEL_CHECK(!scene.find_static_body(entity).valid());
    VOXEL_CHECK(!scene.find_voxel_grid(entity).valid());
}

void test_reused_component_handle_has_no_stale_owner() {
    Scene scene;
    const EntityHandle first = scene.create_entity({"First"});
    const CameraHandle camera = scene.create_camera(first);
    scene.destroy_camera(camera);
    VOXEL_CHECK(!scene.find_camera(first).valid());

    const EntityHandle second = scene.create_entity({"Second"});
    const CameraHandle reused = scene.create_camera(second);
    VOXEL_CHECK(reused.index == camera.index);
    VOXEL_CHECK(reused.generation != camera.generation);
    VOXEL_CHECK(scene.camera_entity(reused) == second);
    VOXEL_CHECK(!scene.find_camera(first).valid());
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, camera] { static_cast<void>(scene.camera_entity(camera)); }));

    const PointLightHandle light = scene.create_point_light(first);
    scene.destroy_entity(first);
    VOXEL_CHECK(!scene.has_point_light(light));
    VOXEL_CHECK(!scene.find_point_light(first).valid());
    VOXEL_CHECK(!scene.find_camera(first).valid());

    const EntityHandle recycled = scene.create_entity({"Recycled"});
    VOXEL_CHECK(recycled.index == first.index);
    VOXEL_CHECK(recycled.generation != first.generation);
    VOXEL_CHECK(!scene.find_point_light(recycled).valid());
    VOXEL_CHECK(!scene.find_camera(recycled).valid());
    const CameraHandle recycled_camera = scene.create_camera(recycled);
    VOXEL_CHECK(scene.find_camera(recycled) == recycled_camera);
    VOXEL_CHECK(scene.camera_entity(recycled_camera) == recycled);
}

void test_lookup_of_dead_entity_is_empty() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Gone"});
    const VoxelBodyHandle body = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{GridDims{1, 1, 1}, {}, VoxelBodyKind::Dynamic, -1});
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);
    const VoxelGridHandle grid = scene.voxel_body_grid(body);
    scene.destroy_entity(entity);
    VOXEL_CHECK(!scene.has_entity(entity));
    VOXEL_CHECK(!scene.has_voxel_body(body));
    VOXEL_CHECK(!scene.has_rigid_body(rigid));
    VOXEL_CHECK(!scene.has_voxel_grid(grid));
    VOXEL_CHECK(!scene.find_voxel_body(entity).valid());
    VOXEL_CHECK(!scene.find_voxel_grid(entity).valid());
    VOXEL_CHECK(!scene.find_rigid_body(entity).valid());
    VOXEL_CHECK(!scene.find_static_body(entity).valid());
    VOXEL_CHECK(!scene.find_camera(EntityHandle{}).valid());
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, body] { static_cast<void>(scene.voxel_body_entity(body)); }));
}

void test_split_pieces_own_their_entities() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Wall"});
    const VoxelBodyHandle body = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{GridDims{3, 1, 1}, {}, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    const MaterialId material = material_band_first(MaterialType::Glass);
    grid.fill({{0, 0, 0}, {2, 0, 0}}, material);
    grid.set(VoxelCoord{1, 0, 0}, 0);
    scene.physics().set_gravity({});
    scene.step_physics();

    VOXEL_CHECK(!scene.voxel_bodies().empty());
    for (const VoxelBodyHandle piece : scene.voxel_bodies()) {
        const EntityHandle owner = scene.voxel_body_entity(piece);
        VOXEL_CHECK(scene.has_entity(owner));
        VOXEL_CHECK(scene.find_voxel_body(owner) == piece);
        VOXEL_CHECK(scene.find_voxel_grid(owner) ==
                    scene.voxel_body_grid(piece));
        const RigidBodyHandle rigid = scene.voxel_body_rigid_body(piece);
        if (rigid.valid()) {
            VOXEL_CHECK(scene.find_rigid_body(owner) == rigid);
            VOXEL_CHECK(scene.rigid_body_entity(rigid) == owner);
        }
    }
}

void test_entity_transform_reaches_every_component() {
    Scene scene;
    const EntityHandle entity = scene.create_entity({"Rig"});
    const CameraHandle camera = scene.create_camera(entity);
    const SpotLightHandle spot = scene.create_spot_light(entity);
    const VoxelGridHandle grid =
        scene.create_voxel_grid(entity, GridDims{1, 1, 1});
    const StaticBodyHandle fixed = scene.create_static_body(entity);
    Transform pose{};
    pose.origin = Vec3{2.0F, 3.0F, 4.0F};
    scene.set_entity_transform(entity, pose);
    VOXEL_CHECK(approx(scene.camera(camera).position(), pose.origin));
    VOXEL_CHECK(approx(scene.spot_light(spot).position(), pose.origin));
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin(), pose.origin));
    VOXEL_CHECK(
        approx(scene.static_body(fixed).transform().origin, pose.origin));
}

} // namespace

void test_entity_components() {
    test_single_component_per_entity();
    test_duplicate_attachment_does_not_mutate();
    test_voxel_body_owns_grid_and_physics_body();
    test_reused_component_handle_has_no_stale_owner();
    test_lookup_of_dead_entity_is_empty();
    test_split_pieces_own_their_entities();
    test_entity_transform_reaches_every_component();
}

} // namespace voxel::test
