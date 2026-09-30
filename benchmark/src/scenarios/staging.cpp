#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>
#include <numeric>
#include <voxel/material.hpp>

namespace voxel::bench {

DirectionalLightHandle add_camera_and_sun(Scene& scene) {
    const CameraHandle camera = scene.create_camera();
    scene.camera(camera).set_perspective(60.0F, ClipRange{0.1F, 600.0F});
    scene.camera(camera).look_at_from({0.0F, 8.0F, 20.0F}, {});
    scene.set_current_camera(camera);
    const DirectionalLightHandle sun = scene.create_directional_light();
    scene.directional_light(sun).set_direction({0.6F, -0.45F, 0.65F});
    scene.directional_light(sun).set_energy(0.9F);
    return sun;
}

VoxelBodyHandle add_slab(Scene& scene, Vec3 origin, GridDims dims,
                         MaterialType material, VoxelBodyKind kind) {
    Transform transform{};
    transform.origin = origin;
    const VoxelBodyHandle body = scene.create_voxel_body(VoxelBodyConfig{
        dims, transform, kind, kind == VoxelBodyKind::Static ? 0 : -1});
    scene.voxel_grid(scene.voxel_body_grid(body))
        .fill({{0, 0, 0}, {dims.x - 1, dims.y - 1, dims.z - 1}},
              material_band_first(material));
    return body;
}

void add_arena(Scene& scene, const ArenaSpec& spec) {
    constexpr std::uint32_t rim_thickness = 2;
    constexpr std::uint32_t rim_height = 25;
    const float voxel = VoxelGrid::voxel_size_meters;
    const float rim = static_cast<float>(rim_thickness) * voxel;
    const float width = static_cast<float>(spec.voxels_x) * voxel;
    const float depth = static_cast<float>(spec.voxels_z) * voxel;
    add_slab(scene,
             {spec.corner.x, -static_cast<float>(spec.floor_thickness) * voxel,
              spec.corner.z},
             {spec.voxels_x, spec.floor_thickness, spec.voxels_z}, spec.floor,
             VoxelBodyKind::Static);
    const auto rim_wall = [&](Vec3 at, GridDims dims) {
        add_slab(scene, at, dims, MaterialType::Unbreakable,
                 VoxelBodyKind::Static);
    };
    const std::uint32_t along_x = spec.voxels_x + 2 * rim_thickness;
    rim_wall({spec.corner.x - rim, 0.0F, spec.corner.z - rim},
             {along_x, rim_height, rim_thickness});
    rim_wall({spec.corner.x - rim, 0.0F, spec.corner.z + depth},
             {along_x, rim_height, rim_thickness});
    rim_wall({spec.corner.x - rim, 0.0F, spec.corner.z},
             {rim_thickness, rim_height, spec.voxels_z});
    rim_wall({spec.corner.x + width, 0.0F, spec.corner.z},
             {rim_thickness, rim_height, spec.voxels_z});
}

VoxelBodyHandle add_masonry_wall(Scene& scene, Vec3 origin, std::uint32_t width,
                                 std::uint32_t height, std::uint32_t depth) {
    constexpr MaterialId mortar = material_band_first(MaterialType::Plaster);
    constexpr MaterialId brick = material_band_first(MaterialType::Brick);
    Transform transform{};
    transform.origin = origin;
    const VoxelBodyHandle wall = scene.create_voxel_body(VoxelBodyConfig{
        GridDims{width, height, depth}, transform, VoxelBodyKind::Static, 1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(wall));
    grid.fill({{0, 0, 0}, {width - 1, height - 1, depth - 1}}, mortar);
    for (std::uint32_t y = 2; y + 1 < height; y += 3) {
        const std::uint32_t offset = (y / 3) % 2 == 0 ? 0U : 3U;
        for (std::uint32_t x = offset; x + 5 <= width; x += 6) {
            grid.fill({{x, y, 0}, {x + 4, y + 1, depth - 1}}, brick);
        }
    }
    return wall;
}

RigidBodyHandle add_projectile(Scene& scene, Vec3 origin,
                               std::uint32_t voxels_across, MaterialType type,
                               Vec3 velocity) {
    Transform transform{};
    transform.origin = origin;
    const VoxelBodyHandle body = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{voxels_across, voxels_across, voxels_across},
                        transform, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    const MaterialId id = material_band_first(type);
    Material material = default_material(id);
    material.restitution = 0.0F;
    grid.set_material(id, material);
    grid.fill(
        {{0, 0, 0}, {voxels_across - 1, voxels_across - 1, voxels_across - 1}},
        id);
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);
    scene.rigid_body(rigid).set_linear_velocity(velocity);
    return rigid;
}

std::vector<std::uint32_t> centre_out_order(std::uint32_t side) {
    std::vector<std::uint32_t> order(static_cast<std::size_t>(side) * side);
    std::iota(order.begin(), order.end(), 0U);
    const float middle = 0.5F * static_cast<float>(side - 1);
    const auto distance = [&](std::uint32_t cell) {
        const std::uint32_t row = cell / side;
        const float dx = static_cast<float>(cell % side) - middle;
        const float dz = static_cast<float>(row) - middle;
        return dx * dx + dz * dz;
    };
    std::ranges::stable_sort(order, [&](std::uint32_t a, std::uint32_t b) {
        return distance(a) < distance(b);
    });
    return order;
}

void add_ground_tile(Scene& scene, Vec3 corner) {
    add_slab(scene, {corner.x, -0.2F, corner.z},
             {max_grid_voxels, 2, max_grid_voxels}, MaterialType::Concrete,
             VoxelBodyKind::Static);
}

VoxelBodyHandle add_building(Scene& scene, Vec3 origin, std::uint32_t width,
                             std::uint32_t height, std::uint32_t depth) {
    constexpr MaterialId brick = material_band_first(MaterialType::Brick);
    constexpr MaterialId glass = material_band_first(MaterialType::Glass);
    constexpr MaterialId roof = material_band_first(MaterialType::Concrete);
    Transform transform{};
    transform.origin = origin;
    const VoxelBodyHandle body = scene.create_voxel_body(VoxelBodyConfig{
        GridDims{width, height, depth}, transform, VoxelBodyKind::Static, 0});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    grid.fill({{0, 0, 0}, {width - 1, height - 1, depth - 1}}, brick);
    grid.fill({{0, height - 2, 0}, {width - 1, height - 1, depth - 1}}, roof);
    for (std::uint32_t y = 6; y + 6 < height; y += 8) {
        for (std::uint32_t x = 4; x + 6 < width; x += 8) {
            grid.fill({{x, y, 0}, {x + 3, y + 3, 0}}, glass);
            grid.fill({{x, y, depth - 1}, {x + 3, y + 3, depth - 1}}, glass);
        }
    }
    return body;
}

float fraction(std::uint32_t index, float step) {
    float whole{};
    return std::modf(static_cast<float>(index) * step, &whole);
}

} // namespace voxel::bench
