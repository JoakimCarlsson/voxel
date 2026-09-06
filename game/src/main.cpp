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

        scene.sun().set_direction(voxel::Vec3{-0.4F, -1.0F, -0.6F});
    }

    void update(voxel::Scene&, const voxel::FrameInfo&) override {}

  private:
    voxel::CameraHandle camera_{};
};

} // namespace

int main() {
    DemoApp app;
    return voxel::run(app);
}
