#include "tests/check.hpp"

#include <cstddef>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

constexpr MaterialId mortar_id = material_band_first(MaterialType::Plaster);
constexpr MaterialId brick_id = material_band_first(MaterialType::Brick);
constexpr MaterialId glass_id = material_band_first(MaterialType::Glass);
constexpr MaterialId metal_id = material_band_first(MaterialType::HardMetal);
constexpr MaterialId unbreakable_id =
    material_band_first(MaterialType::Unbreakable);

[[nodiscard]] std::size_t solid_voxels(const Scene& scene) {
    std::size_t result{};
    for (const VoxelBodyHandle body : scene.voxel_bodies()) {
        for (const MaterialId material :
             scene.voxel_grid(scene.voxel_body_grid(body)).materials()) {
            result += material != 0 ? 1U : 0U;
        }
    }
    return result;
}

void test_body_ownership_and_colliders() {
    Scene scene;
    const VoxelBodyHandle handle = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{2, 1, 1}, {}, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(handle));
    grid.fill({{0, 0, 0}, {1, 0, 0}}, glass_id);
    scene.physics().set_gravity({});
    scene.step_physics();

    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(handle);
    VOXEL_CHECK(scene.has_voxel_body(handle));
    VOXEL_CHECK(scene.voxel_body_kind(handle) == VoxelBodyKind::Dynamic);
    VOXEL_CHECK(!scene.voxel_body_static_body(handle).valid());
    VOXEL_CHECK(scene.rigid_body(rigid).shape_count() == 1);
    VOXEL_CHECK(approx(scene.rigid_body(rigid).mass(), 5.0F));

    const VoxelGridHandle owned_grid = scene.voxel_body_grid(handle);
    scene.destroy_voxel_body(handle);
    VOXEL_CHECK(!scene.has_voxel_body(handle));
    VOXEL_CHECK(!scene.has_voxel_grid(owned_grid));
    VOXEL_CHECK(!scene.has_rigid_body(rigid));
}

void test_unphysical_voxels_have_no_collider() {
    constexpr MaterialId unphysical_id =
        material_band_first(MaterialType::Unphysical);
    Scene scene;
    const VoxelBodyHandle handle = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{2, 1, 1}, {}, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(handle));
    grid.fill({{0, 0, 0}, {1, 0, 0}}, unphysical_id);
    scene.physics().set_gravity({});
    scene.step_physics();

    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(handle);
    VOXEL_CHECK(scene.rigid_body(rigid).shape_count() == 0);
    VOXEL_CHECK(grid.at({0, 0, 0}) == unphysical_id);

    grid.set({0, 0, 0}, glass_id);
    scene.step_physics();
    VOXEL_CHECK(scene.rigid_body(rigid).shape_count() == 1);
}

void test_impact_conserves_voxels(bool reuse_handles) {
    Scene scene;
    if (reuse_handles) {
        const auto discarded = scene.create_voxel_body(
            VoxelBodyConfig{GridDims{1, 1, 1}, {}, VoxelBodyKind::Dynamic, -1});
        scene.destroy_voxel_body(discarded);
        const auto unmanaged = scene.create_rigid_body();
        scene.rigid_body(unmanaged).set_gravity_scale(0.0F);
        static_cast<void>(scene.create_static_body());
    }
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

    bool broke{};
    for (std::size_t i = 0; i < 180 && !broke; ++i) {
        scene.step_physics();
        broke = scene.destruction_stats().failed_voxels > 0;
    }
    VOXEL_CHECK(broke);
    VOXEL_CHECK(scene.voxel_bodies().size() > 2);
    VOXEL_CHECK(solid_voxels(scene) == 4);
}

void test_masonry_breaks_into_chunks() {
    constexpr std::uint32_t width = 24;
    constexpr std::uint32_t depth = 3;
    constexpr std::uint32_t height = 14;
    Scene scene;
    scene.physics().set_gravity({});
    scene.destruction_settings().minimum_impact_speed = 4.0F;
    scene.destruction_settings().maximum_damage_radius = 0.25F;

    const VoxelBodyHandle wall = scene.create_voxel_body(VoxelBodyConfig{
        GridDims{width, height, depth}, {}, VoxelBodyKind::Static, 1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(wall));
    grid.fill({{0, 0, 0}, {width - 1, height - 1, depth - 1}}, mortar_id);
    for (std::uint32_t y = 2; y + 1 < height; y += 3) {
        const std::uint32_t offset = (y / 3) % 2 == 0 ? 0U : 3U;
        for (std::uint32_t x = offset; x + 5 <= width; x += 6) {
            grid.fill({{x, y, 0}, {x + 4, y + 1, depth - 1}}, brick_id);
        }
    }
    const std::size_t masonry = solid_voxels(scene);

    Transform shot{};
    shot.origin = {1.0F, 0.6F, 1.0F};
    const VoxelBodyHandle hammer = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{3, 3, 3}, shot, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& hammer_grid = scene.voxel_grid(scene.voxel_body_grid(hammer));
    hammer_grid.fill({{0, 0, 0}, {2, 2, 2}},
                     material_band_first(MaterialType::HeavyMetal));
    scene.rigid_body(scene.voxel_body_rigid_body(hammer))
        .set_linear_velocity({0.0F, 0.0F, -12.0F});

    std::uint32_t failed{};
    for (std::size_t step = 0; step < 120; ++step) {
        scene.step_physics();
        failed += scene.destruction_stats().failed_voxels;
    }

    std::size_t pieces{};
    std::size_t largest{};
    for (const VoxelBodyHandle body : scene.voxel_bodies()) {
        if (body == wall || body == hammer) {
            continue;
        }
        std::size_t count{};
        for (const MaterialId material :
             scene.voxel_grid(scene.voxel_body_grid(body)).materials()) {
            count += material != 0 ? 1U : 0U;
        }
        ++pieces;
        largest = std::max(largest, count);
    }

    VOXEL_CHECK(failed > 0);
    VOXEL_CHECK(pieces > 0);
    VOXEL_CHECK(largest > 8);
    VOXEL_CHECK(pieces < 16);
    VOXEL_CHECK(failed < masonry / 4);
    VOXEL_CHECK(solid_voxels(scene) == masonry + 27);
}

} // namespace

void test_voxel_destruction() {
    test_body_ownership_and_colliders();
    test_unphysical_voxels_have_no_collider();
    test_impact_conserves_voxels(false);
    test_impact_conserves_voxels(true);
    test_masonry_breaks_into_chunks();
}

} // namespace voxel::test
