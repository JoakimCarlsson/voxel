#include <voxel/engine.hpp>

namespace {

constexpr voxel::MaterialId floor_material = 1;
constexpr voxel::MaterialId x_marker_material = 2;
constexpr voxel::MaterialId y_marker_material = 3;
constexpr voxel::MaterialId z_marker_material = 4;
constexpr voxel::MaterialId block_material = 5;

class DemoApp final : public voxel::App {
  public:
    void start(voxel::Scene& scene) override {
        const voxel::VoxelGridHandle grid_handle =
            scene.create_voxel_grid(voxel::GridDims{16, 8, 16});
        voxel::VoxelGrid& grid = scene.voxel_grid(grid_handle);
        grid.set_material(floor_material,
                          voxel::Material{voxel::Color{0.55F, 0.55F, 0.58F}});
        grid.set_material(x_marker_material,
                          voxel::Material{voxel::Color{0.85F, 0.10F, 0.10F}});
        grid.set_material(y_marker_material,
                          voxel::Material{voxel::Color{0.10F, 0.75F, 0.15F}});
        grid.set_material(z_marker_material,
                          voxel::Material{voxel::Color{0.10F, 0.25F, 0.90F}});
        grid.set_material(block_material,
                          voxel::Material{voxel::Color{0.95F, 0.50F, 0.10F}});
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                  voxel::VoxelCoord{15, 0, 15}},
                  floor_material);
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{6, 1, 6},
                                  voxel::VoxelCoord{8, 3, 8}},
                  block_material);
        grid.set(voxel::VoxelCoord{15, 1, 0}, x_marker_material);
        grid.set(voxel::VoxelCoord{0, 7, 0}, y_marker_material);
        grid.set(voxel::VoxelCoord{0, 1, 15}, z_marker_material);

        camera_ = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
        camera.look_at_from(voxel::Vec3{3.4F, 2.2F, 3.6F},
                            voxel::Vec3{0.8F, 0.3F, 0.8F});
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
    voxel::CameraHandle camera_{};
    voxel::DirectionalLightHandle sun_{};
};

} // namespace

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.width = 1920, .height = 1080};
    return voxel::run(app, window);
}
