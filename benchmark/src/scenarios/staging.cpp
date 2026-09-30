#include "scenarios/staging.hpp"

#include <cmath>
#include <voxel/material.hpp>

namespace voxel::bench {

void add_camera_and_sun(Scene& scene) {
    const CameraHandle camera = scene.create_camera();
    scene.camera(camera).set_perspective(60.0F, ClipRange{0.1F, 600.0F});
    scene.camera(camera).look_at_from({0.0F, 8.0F, 20.0F}, {});
    scene.set_current_camera(camera);
    const DirectionalLightHandle sun = scene.create_directional_light();
    scene.directional_light(sun).set_direction({0.6F, -0.45F, 0.65F});
    scene.directional_light(sun).set_energy(0.9F);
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
    scene.voxel_grid(scene.voxel_body_grid(body))
        .fill({{0, 0, 0},
               {voxels_across - 1, voxels_across - 1, voxels_across - 1}},
              material_band_first(type));
    const RigidBodyHandle rigid = scene.voxel_body_rigid_body(body);
    scene.rigid_body(rigid).set_linear_velocity(velocity);
    return rigid;
}

float fraction(std::uint32_t index, float step) {
    float whole{};
    return std::modf(static_cast<float>(index) * step, &whole);
}

} // namespace voxel::bench
