#include <algorithm>
#include <cmath>
#include <voxel/engine.hpp>

namespace {

constexpr voxel::MaterialId floor_material =
    voxel::material_band_first(voxel::MaterialType::Concrete);

constexpr float voxel_size = voxel::VoxelGrid::voxel_size_meters;
constexpr std::uint32_t floor_voxels = 128;
constexpr float floor_half = 0.5F * floor_voxels * voxel_size;

class DemoApp final : public voxel::App {
  public:
    void configure_input(voxel::InputMap& input_map) override {
        input_map.bind_mouse_button("pan_camera", voxel::MouseButton::left);
        input_map.bind_mouse_button("orbit_camera", voxel::MouseButton::right);
    }

    void start(voxel::Scene& scene) override {
        build_floor(scene);

        scene.physics().debug().draw_colliders = true;

        camera_ = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
        update_camera(camera);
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

    void update(voxel::Scene& scene, const voxel::FrameInfo&) override {
        voxel::Input& input = voxel::Input::get();
        voxel::Camera& camera = scene.camera(camera_);
        if (input.is_action_pressed("pan_camera")) {
            const voxel::Vec2 delta = input.mouse_delta();
            const float scale = orbit_distance_ * pan_meters_per_pixel;
            orbit_target_ = orbit_target_ - camera.right() * (delta.x * scale) +
                            camera.up() * (delta.y * scale);
        }
        if (input.is_action_pressed("orbit_camera")) {
            const voxel::Vec2 delta = input.mouse_delta();
            orbit_yaw_ -= delta.x * orbit_radians_per_pixel;
            orbit_pitch_ =
                std::clamp(orbit_pitch_ - delta.y * orbit_radians_per_pixel,
                           min_orbit_pitch, max_orbit_pitch);
        }

        const float wheel = input.mouse_wheel().y;
        if (wheel != 0.0F) {
            orbit_distance_ =
                std::clamp(orbit_distance_ * std::exp(-wheel * zoom_rate),
                           min_orbit_distance, max_orbit_distance);
        }

        update_camera(camera);
    }

  private:
    void update_camera(voxel::Camera& camera) const {
        const float horizontal = orbit_distance_ * std::cos(orbit_pitch_);
        const voxel::Vec3 position{
            orbit_target_.x + horizontal * std::sin(orbit_yaw_),
            orbit_target_.y + orbit_distance_ * std::sin(orbit_pitch_),
            orbit_target_.z + horizontal * std::cos(orbit_yaw_)};
        camera.look_at_from(position, orbit_target_);
    }

    static void build_floor(voxel::Scene& scene) {
        const voxel::VoxelGridHandle handle = scene.create_voxel_grid(
            voxel::GridDims{floor_voxels, 1, floor_voxels});
        voxel::VoxelGrid& grid = scene.voxel_grid(handle);
        grid.set_origin(voxel::Vec3{-floor_half, 0.0F, -floor_half});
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
        slab.transform.origin = voxel::Vec3{0.0F, 0.5F * voxel_size, 0.0F};
        scene.static_body(ground).add_box(slab);
    }

    voxel::CameraHandle camera_{};
    voxel::DirectionalLightHandle sun_{};
    voxel::Vec3 orbit_target_{0.0F, 0.4F, 0.0F};
    float orbit_yaw_{0.706F};
    float orbit_pitch_{0.493F};
    float orbit_distance_{10.12F};

    static constexpr float orbit_radians_per_pixel = 0.005F;
    static constexpr float pan_meters_per_pixel = 0.0015F;
    static constexpr float zoom_rate = 0.12F;
    static constexpr float min_orbit_pitch = -1.45F;
    static constexpr float max_orbit_pitch = 1.45F;
    static constexpr float min_orbit_distance = 1.0F;
    static constexpr float max_orbit_distance = 40.0F;
};

} // namespace

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.width = 1920, .height = 1080};
    return voxel::run(app, window);
}
