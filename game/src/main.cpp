#include <array>
#include <voxel/engine.hpp>

namespace {

constexpr voxel::MaterialId floor_material = 1;
constexpr voxel::MaterialId x_marker_material = 2;
constexpr voxel::MaterialId y_marker_material = 3;
constexpr voxel::MaterialId z_marker_material = 4;
constexpr voxel::MaterialId block_material = 5;
constexpr voxel::MaterialId crate_material = 1;

constexpr float voxel_size = voxel::VoxelGrid::voxel_size_meters;
constexpr std::uint32_t floor_voxels = 128;
constexpr float floor_half = 0.5F * floor_voxels * voxel_size;
constexpr std::uint32_t crate_voxels = 3;
constexpr float crate_half = 0.5F * crate_voxels * voxel_size;

struct CrateSpawn {
    voxel::Vec3 position{};
    voxel::Vec3 spin_axis{};
    float tilt_degrees{};
    voxel::Color color{};
};

constexpr std::array<CrateSpawn, 6> crate_spawns{
    CrateSpawn{
        {2.0F, 1.0F, 2.0F}, {0.0F, 0.0F, 1.0F}, 8.0F, {0.95F, 0.50F, 0.10F}},
    CrateSpawn{
        {3.4F, 1.6F, 2.2F}, {1.0F, 0.0F, 0.0F}, 20.0F, {0.90F, 0.35F, 0.15F}},
    CrateSpawn{
        {2.2F, 2.2F, 3.6F}, {1.0F, 0.0F, 1.0F}, 35.0F, {0.98F, 0.62F, 0.20F}},
    CrateSpawn{
        {4.6F, 2.8F, 4.2F}, {0.0F, 1.0F, 1.0F}, 12.0F, {0.85F, 0.45F, 0.25F}},
    CrateSpawn{
        {5.2F, 3.4F, 2.6F}, {1.0F, 1.0F, 0.0F}, 45.0F, {1.00F, 0.55F, 0.05F}},
    CrateSpawn{
        {3.0F, 4.0F, 5.0F}, {0.0F, 0.0F, 1.0F}, 60.0F, {0.92F, 0.40F, 0.10F}},
};

class DemoApp final : public voxel::App {
  public:
    void start(voxel::Scene& scene) override {
        build_floor(scene);
        build_markers(scene);

        for (const CrateSpawn& spawn : crate_spawns) {
            spawn_crate(scene, spawn);
        }

        scene.physics().debug().draw_colliders = true;

        camera_ = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
        camera.look_at_from(voxel::Vec3{9.0F, 5.2F, 10.0F},
                            voxel::Vec3{3.2F, 0.4F, 3.2F});
        scene.set_current_camera(camera_);

        sun_ = scene.create_directional_light();
        voxel::DirectionalLight& sun = scene.directional_light(sun_);
        sun.set_direction(voxel::Vec3{0.6F, -0.45F, 0.65F});
        sun.set_color(voxel::Color{1.0F, 0.96F, 0.9F});
        sun.set_energy(0.6F);
        sun.set_angular_size(1.5F);

        const voxel::PointLightHandle point_handle = scene.create_point_light();
        voxel::PointLight& point = scene.point_light(point_handle);
        point.set_position(voxel::Vec3{1.25F, 0.45F, 0.7F});
        point.set_color(voxel::Color{1.0F, 0.6F, 0.3F});
        point.set_energy(0.25F);
        point.set_range(2.5F);
        point.set_size(0.05F);

        const voxel::SpotLightHandle spot_handle = scene.create_spot_light();
        voxel::SpotLight& spot = scene.spot_light(spot_handle);
        spot.look_at_from(voxel::Vec3{0.2F, 1.3F, 1.5F},
                          voxel::Vec3{0.75F, 0.4F, 0.75F});
        spot.set_color(voxel::Color{0.6F, 0.75F, 1.0F});
        spot.set_energy(0.4F);
        spot.set_range(4.0F);
        spot.set_angle(30.0F);
        spot.set_angle_blend(0.5F);

        voxel::Environment& environment = scene.environment();
        environment.set_background_mode(voxel::BackgroundMode::Sky);
        environment.set_ambient_source(voxel::AmbientSource::Sky);
        environment.set_ambient_occlusion_enabled(true);
        environment.set_exposure(0.8F);
        environment.set_tonemapper(voxel::Tonemapper::Aces);
    }

    void update(voxel::Scene&, const voxel::FrameInfo&) override {}

  private:
    static void build_floor(voxel::Scene& scene) {
        const voxel::VoxelGridHandle handle = scene.create_voxel_grid(
            voxel::GridDims{floor_voxels, 1, floor_voxels});
        voxel::VoxelGrid& grid = scene.voxel_grid(handle);
        grid.set_material(floor_material,
                          voxel::Material{voxel::Color{0.55F, 0.55F, 0.58F}});
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                  voxel::VoxelCoord{floor_voxels - 1, 0,
                                                    floor_voxels - 1}},
                  floor_material);

        const voxel::StaticBodyHandle ground = scene.create_static_body();
        voxel::BoxShape slab{};
        slab.half_extents =
            voxel::Vec3{floor_half, 0.5F * voxel_size, floor_half};
        slab.transform.origin =
            voxel::Vec3{floor_half, 0.5F * voxel_size, floor_half};
        scene.static_body(ground).add_box(slab);
    }

    static void build_markers(voxel::Scene& scene) {
        const voxel::VoxelGridHandle handle =
            scene.create_voxel_grid(voxel::GridDims{16, 8, 16});
        voxel::VoxelGrid& grid = scene.voxel_grid(handle);
        grid.set_material(x_marker_material,
                          voxel::Material{voxel::Color{0.85F, 0.10F, 0.10F}});
        grid.set_material(y_marker_material,
                          voxel::Material{voxel::Color{0.10F, 0.75F, 0.15F}});
        grid.set_material(z_marker_material,
                          voxel::Material{voxel::Color{0.10F, 0.25F, 0.90F}});
        grid.set_material(block_material,
                          voxel::Material{voxel::Color{0.95F, 0.50F, 0.10F}});
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{6, 1, 6},
                                  voxel::VoxelCoord{8, 3, 8}},
                  block_material);
        grid.set(voxel::VoxelCoord{15, 1, 0}, x_marker_material);
        grid.set(voxel::VoxelCoord{0, 7, 0}, y_marker_material);
        grid.set(voxel::VoxelCoord{0, 1, 15}, z_marker_material);

        const voxel::StaticBodyHandle block = scene.create_static_body();
        voxel::BoxShape shape{};
        shape.half_extents = voxel::Vec3{0.15F, 0.15F, 0.15F};
        shape.transform.origin = voxel::Vec3{0.75F, 0.25F, 0.75F};
        scene.static_body(block).add_box(shape);
    }

    static void spawn_crate(voxel::Scene& scene, const CrateSpawn& spawn) {
        const voxel::VoxelGridHandle grid_handle = scene.create_voxel_grid(
            voxel::GridDims{crate_voxels, crate_voxels, crate_voxels});
        voxel::VoxelGrid& grid = scene.voxel_grid(grid_handle);
        grid.set_material(crate_material, voxel::Material{spawn.color});
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                  voxel::VoxelCoord{crate_voxels - 1,
                                                    crate_voxels - 1,
                                                    crate_voxels - 1}},
                  crate_material);

        const voxel::RigidBodyHandle body_handle = scene.create_rigid_body();
        voxel::RigidBody& body = scene.rigid_body(body_handle);
        voxel::BoxShape shape{};
        shape.half_extents = voxel::Vec3{crate_half, crate_half, crate_half};
        shape.transform.origin =
            voxel::Vec3{crate_half, crate_half, crate_half};
        shape.material.density = 600.0F;
        shape.material.rolling_resistance = 0.1F;
        body.add_box(shape);
        body.set_rotation(voxel::quat_from_axis_angle(
            spawn.spin_axis, voxel::radians(spawn.tilt_degrees)));
        body.set_position(spawn.position);
        body.set_angular_velocity(spawn.spin_axis * 0.5F);
        body.set_voxel_grid(grid_handle);
    }

    voxel::CameraHandle camera_{};
    voxel::DirectionalLightHandle sun_{};
};

} // namespace

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.width = 1920, .height = 1080};
    return voxel::run(app, window);
}
