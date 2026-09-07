#include <voxel/engine.hpp>

namespace {

constexpr voxel::MaterialId floor_material =
    voxel::material_band_first(voxel::MaterialType::Concrete);

constexpr float voxel_size = voxel::VoxelGrid::voxel_size_meters;
constexpr std::uint32_t floor_voxels = 128;
constexpr float floor_half = 0.5F * floor_voxels * voxel_size;

class DemoApp final : public voxel::App {
  public:
    void start(voxel::Scene& scene) override {
        build_floor(scene);
        build_material_row(scene);

        scene.physics().debug().draw_colliders = true;

        camera_ = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
        camera.look_at_from(voxel::Vec3{7.0F, 3.4F, 11.0F},
                            voxel::Vec3{7.0F, 0.3F, 1.3F});
        scene.set_current_camera(camera_);

        sun_ = scene.create_directional_light();
        voxel::DirectionalLight& sun = scene.directional_light(sun_);
        sun.set_direction(voxel::Vec3{0.6F, -0.45F, 0.65F});
        sun.set_color(voxel::Color{1.0F, 0.96F, 0.9F});
        sun.set_energy(0.6F);
        sun.set_angular_size(1.5F);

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
        voxel::Material floor = voxel::default_material(floor_material);
        floor.color = voxel::Color{0.55F, 0.55F, 0.58F};
        grid.set_material(floor_material, floor);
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

    static void build_material_row(voxel::Scene& scene) {
        constexpr std::uint32_t block = 6;
        constexpr std::uint32_t pitch = 9;
        std::uint32_t column = 0;
        for (const voxel::MaterialBand& band : voxel::material_bands) {
            const voxel::MaterialId id = voxel::material_band_first(band.type);
            const voxel::VoxelGridHandle handle = scene.create_voxel_grid(
                voxel::GridDims{block, block, block},
                voxel::Vec3{static_cast<float>(column * pitch) * voxel_size,
                            voxel_size, 1.0F});
            voxel::VoxelGrid& grid = scene.voxel_grid(handle);
            grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                      voxel::VoxelCoord{block - 1, block - 1,
                                                        block - 1}},
                      id);
            ++column;
        }

        const voxel::MaterialId lamp_id =
            voxel::material_band_first(voxel::MaterialType::Plastic);
        const voxel::VoxelGridHandle lamp_handle = scene.create_voxel_grid(
            voxel::GridDims{block, block, block},
            voxel::Vec3{static_cast<float>(column * pitch) * voxel_size,
                        voxel_size, 1.0F});
        voxel::VoxelGrid& lamp_grid = scene.voxel_grid(lamp_handle);
        voxel::Material lamp = voxel::default_material(lamp_id);
        lamp.color = voxel::Color{1.0F, 0.55F, 0.15F};
        lamp.emissive = 4.0F;
        lamp_grid.set_material(lamp_id, lamp);
        lamp_grid.fill(
            voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                            voxel::VoxelCoord{block - 1, block - 1, block - 1}},
            lamp_id);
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
