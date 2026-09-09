#include "tests/check.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] std::size_t count_kind(const Scene& scene, SceneChangeKind kind) {
    return static_cast<std::size_t>(
        std::ranges::count(scene.changes(), kind, &SceneChange::kind));
}

[[nodiscard]] std::size_t count_entity(const Scene& scene, SceneChangeKind kind,
                                       EntityHandle entity) {
    return static_cast<std::size_t>(std::ranges::count_if(
        scene.changes(), [kind, entity](const SceneChange& change) {
            return change.kind == kind && change.entity == entity;
        }));
}

[[nodiscard]] bool sequence_is_monotonic(const Scene& scene) {
    std::uint64_t previous = 0;
    for (const SceneChange& change : scene.changes()) {
        if (change.sequence <= previous) {
            return false;
        }
        previous = change.sequence;
    }
    return true;
}

void test_queue_defers_destruction() {
    Scene scene;
    const EntityHandle crate = scene.create_entity({"Crate"});
    const VoxelBodyHandle body = scene.create_voxel_body(
        crate, VoxelBodyConfig{GridDims{2, 2, 2}, {}, VoxelBodyKind::Dynamic});
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);

    VOXEL_CHECK(!scene.is_destroy_queued(crate));
    scene.queue_destroy_entity(crate);
    VOXEL_CHECK(scene.is_destroy_queued(crate));
    VOXEL_CHECK(scene.queued_destroy_entities().size() == 1);
    VOXEL_CHECK(scene.queued_destroy_entities()[0] == crate);

    VOXEL_CHECK(scene.has_entity(crate));
    VOXEL_CHECK(scene.has_voxel_body(body));
    VOXEL_CHECK(scene.has_rigid_body(rigid));
    scene.step_physics();
    VOXEL_CHECK(scene.has_entity(crate));
    VOXEL_CHECK(scene.has_voxel_body(body));

    scene.queue_destroy_entity(crate);
    VOXEL_CHECK(scene.queued_destroy_entities().size() == 1);
    VOXEL_CHECK(
        count_entity(scene, SceneChangeKind::EntityDestroyQueued, crate) == 1);

    scene.flush_destroy_queue();
    VOXEL_CHECK(scene.queued_destroy_entities().empty());
    VOXEL_CHECK(!scene.is_destroy_queued(crate));
    VOXEL_CHECK(!scene.has_entity(crate));
    VOXEL_CHECK(!scene.has_voxel_body(body));
    VOXEL_CHECK(!scene.has_rigid_body(rigid));
    VOXEL_CHECK(scene.voxel_grids().empty());
    VOXEL_CHECK(scene.entities().empty());

    scene.flush_destroy_queue();
    VOXEL_CHECK(scene.changes().empty());
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, crate] { scene.queue_destroy_entity(crate); }));
    VOXEL_CHECK(!scene.is_destroy_queued(crate));
    VOXEL_CHECK(!scene.is_destroy_queued(EntityHandle{}));
}

void test_flush_uses_handle_order() {
    Scene scene;
    const EntityHandle first = scene.create_entity({"First"});
    const EntityHandle second = scene.create_entity({"Second"});
    const EntityHandle third = scene.create_entity({"Third"});
    scene.queue_destroy_entity(third);
    scene.queue_destroy_entity(first);
    scene.queue_destroy_entity(second);
    scene.flush_destroy_queue();

    std::vector<std::uint32_t> destroyed;
    for (const SceneChange& change : scene.changes()) {
        if (change.kind == SceneChangeKind::EntityDestroyed) {
            destroyed.push_back(change.entity.index);
        }
    }
    VOXEL_CHECK(destroyed.size() == 3);
    VOXEL_CHECK(std::ranges::is_sorted(destroyed));
    VOXEL_CHECK(scene.entities().empty());
}

void test_recursive_destruction_emits_once() {
    Scene scene;
    const EntityHandle root = scene.create_entity({"Root"});
    const EntityHandle child = scene.create_entity({"Child", {}, root});
    const EntityHandle leaf = scene.create_entity({"Leaf", {}, child});
    const PointLightHandle light = scene.create_point_light(child);
    const VoxelBodyHandle body = scene.create_voxel_body(
        leaf, VoxelBodyConfig{GridDims{2, 2, 2}, {}, VoxelBodyKind::Dynamic});
    const VoxelGridHandle grid = scene.voxel_body_grid(body);
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);

    scene.queue_destroy_entity(root);
    scene.queue_destroy_entity(child);
    scene.queue_destroy_entity(leaf);
    VOXEL_CHECK(scene.queued_destroy_entities().size() == 3);
    scene.flush_destroy_queue();

    VOXEL_CHECK(scene.entities().empty());
    VOXEL_CHECK(count_kind(scene, SceneChangeKind::EntityDestroyed) == 3);
    VOXEL_CHECK(count_entity(scene, SceneChangeKind::EntityDestroyed, root) ==
                1);
    VOXEL_CHECK(count_entity(scene, SceneChangeKind::EntityDestroyed, child) ==
                1);
    VOXEL_CHECK(count_entity(scene, SceneChangeKind::EntityDestroyed, leaf) ==
                1);
    VOXEL_CHECK(count_kind(scene, SceneChangeKind::ComponentRemoved) == 4);
    VOXEL_CHECK(sequence_is_monotonic(scene));

    const auto removed = [&scene](SceneComponentKind kind, auto handle) {
        return std::ranges::count_if(
                   scene.changes(), [kind, handle](const SceneChange& change) {
                       return change.kind ==
                                  SceneChangeKind::ComponentRemoved &&
                              refers_to(change.component, kind, handle);
                   }) == 1;
    };
    VOXEL_CHECK(removed(SceneComponentKind::PointLight, light));
    VOXEL_CHECK(removed(SceneComponentKind::VoxelBody, body));
    VOXEL_CHECK(removed(SceneComponentKind::VoxelGrid, grid));
    VOXEL_CHECK(removed(SceneComponentKind::RigidBody, rigid));

    const auto descendant_before_ancestor = [&scene](EntityHandle descendant,
                                                     EntityHandle ancestor) {
        const auto& changes = scene.changes();
        const auto position = [&changes](EntityHandle entity) {
            return std::ranges::find_if(
                changes, [entity](const SceneChange& change) {
                    return change.kind == SceneChangeKind::EntityDestroyed &&
                           change.entity == entity;
                });
        };
        return position(descendant) < position(ancestor);
    };
    VOXEL_CHECK(descendant_before_ancestor(leaf, child));
    VOXEL_CHECK(descendant_before_ancestor(child, root));
}

void test_queue_cannot_alias_a_reused_slot() {
    Scene scene;
    const EntityHandle first = scene.create_entity({"First"});
    scene.queue_destroy_entity(first);
    scene.destroy_entity(first);
    const EntityHandle reused = scene.create_entity({"Reused"});
    VOXEL_CHECK(reused.index == first.index);
    VOXEL_CHECK(reused.generation != first.generation);
    VOXEL_CHECK(scene.is_destroy_queued(first));
    VOXEL_CHECK(!scene.is_destroy_queued(reused));

    scene.flush_destroy_queue();
    VOXEL_CHECK(scene.has_entity(reused));
    VOXEL_CHECK(scene.entities().size() == 1);
    VOXEL_CHECK(count_entity(scene, SceneChangeKind::EntityDestroyed, reused) ==
                0);
}

void test_change_stream_window() {
    Scene scene;
    VOXEL_CHECK(scene.changes().empty());
    VOXEL_CHECK(scene.change_sequence() == 0);

    const EntityHandle entity = scene.create_entity({"Rig"});
    const CameraHandle camera = scene.create_camera(entity);
    VOXEL_CHECK(scene.changes().size() == 2);
    VOXEL_CHECK(scene.change_sequence() == 2);
    VOXEL_CHECK(scene.changes()[0].kind == SceneChangeKind::EntityCreated);
    VOXEL_CHECK(scene.changes()[0].entity == entity);
    VOXEL_CHECK(scene.changes()[0].sequence == 1);
    VOXEL_CHECK(scene.changes()[1].kind == SceneChangeKind::ComponentAttached);
    VOXEL_CHECK(scene.changes()[1].entity == entity);
    VOXEL_CHECK(refers_to(scene.changes()[1].component,
                          SceneComponentKind::Camera, camera));
    VOXEL_CHECK(!scene.changes()[0].component.valid());

    scene.destroy_camera(camera);
    VOXEL_CHECK(scene.changes().size() == 3);
    VOXEL_CHECK(scene.changes()[2].kind == SceneChangeKind::ComponentRemoved);

    scene.flush_destroy_queue();
    VOXEL_CHECK(scene.changes().empty());
    VOXEL_CHECK(scene.change_sequence() == 3);

    const EntityHandle other = scene.create_entity({"Other"});
    VOXEL_CHECK(scene.changes().size() == 1);
    VOXEL_CHECK(scene.changes()[0].sequence == 4);
    scene.queue_destroy_entity(other);
    VOXEL_CHECK(scene.changes().size() == 2);
    VOXEL_CHECK(scene.changes()[1].kind ==
                SceneChangeKind::EntityDestroyQueued);
    VOXEL_CHECK(scene.changes()[1].entity == other);
    scene.flush_destroy_queue();
    VOXEL_CHECK(scene.changes().size() == 1);
    VOXEL_CHECK(scene.changes()[0].kind == SceneChangeKind::EntityDestroyed);
    VOXEL_CHECK(scene.changes()[0].entity == other);
    VOXEL_CHECK(scene.change_sequence() == 6);
}

void test_split_changes_follow_body_splits() {
    constexpr MaterialId glass_id = material_band_first(MaterialType::Glass);
    constexpr MaterialId metal_id =
        material_band_first(MaterialType::HardMetal);
    constexpr MaterialId unbreakable_id =
        material_band_first(MaterialType::Unbreakable);

    Scene scene;
    scene.destruction_settings().minimum_impact_speed = 0.5F;
    scene.destruction_settings().maximum_damage_radius = 0.09F;

    const VoxelBodyHandle target = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{3, 1, 1}, {}, VoxelBodyKind::Static, 0});
    VoxelGrid& target_grid = scene.voxel_grid(scene.voxel_body_grid(target));
    Material weak = default_material(glass_id);
    weak.density = 500.0F;
    weak.strength = 1.0F;
    target_grid.set_material(glass_id, weak);
    Material strong = default_material(unbreakable_id);
    strong.density = 500.0F;
    target_grid.set_material(unbreakable_id, strong);
    target_grid.fill({{0, 0, 0}, {2, 0, 0}}, unbreakable_id);
    target_grid.set({1, 0, 0}, glass_id);

    Transform falling_transform{};
    falling_transform.origin = {0.1F, 0.8F, 0.0F};
    const VoxelBodyHandle falling = scene.create_voxel_body(VoxelBodyConfig{
        GridDims{1, 1, 1}, falling_transform, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& falling_grid = scene.voxel_grid(scene.voxel_body_grid(falling));
    Material impactor = default_material(metal_id);
    impactor.density = 20000.0F;
    falling_grid.set_material(metal_id, impactor);
    falling_grid.set({0, 0, 0}, metal_id);

    bool split{};
    for (std::size_t i = 0; i < 180 && !split; ++i) {
        scene.flush_destroy_queue();
        scene.step_physics();
        split = !scene.voxel_body_splits().empty();
    }
    VOXEL_CHECK(split);

    const auto splits = scene.voxel_body_splits();
    std::vector<SceneChange> split_changes;
    for (const SceneChange& change : scene.changes()) {
        if (change.kind == SceneChangeKind::VoxelBodySplit) {
            split_changes.push_back(change);
        }
    }
    VOXEL_CHECK(split_changes.size() == splits.size());
    for (std::size_t i = 0; i < split_changes.size(); ++i) {
        VOXEL_CHECK(split_changes[i].entity == splits[i].source);
        VOXEL_CHECK(split_changes[i].related == splits[i].piece);
        VOXEL_CHECK(refers_to(split_changes[i].component,
                              SceneComponentKind::VoxelBody, splits[i].body));
        VOXEL_CHECK((split_changes[i].entity == split_changes[i].related) ==
                    splits[i].retained_source);
    }
    const auto piece_splits =
        std::ranges::count_if(split_changes, [](const SceneChange& change) {
            return change.entity != change.related;
        });
    VOXEL_CHECK(static_cast<std::size_t>(
                    count_kind(scene, SceneChangeKind::EntityCreated)) ==
                static_cast<std::size_t>(piece_splits));
    VOXEL_CHECK(sequence_is_monotonic(scene));
}

} // namespace

void test_scene_changes() {
    test_queue_defers_destruction();
    test_flush_uses_handle_order();
    test_recursive_destruction_emits_once();
    test_queue_cannot_alias_a_reused_slot();
    test_change_stream_window();
    test_split_changes_follow_body_splits();
}

} // namespace voxel::test
