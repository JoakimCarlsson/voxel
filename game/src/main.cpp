#include "fps_controller.hpp"

#include <algorithm>
#include <cmath>
#include <vector>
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
        input_map.bind_key("move_forward", voxel::Key::w);
        input_map.bind_key("move_back", voxel::Key::s);
        input_map.bind_key("strafe_left", voxel::Key::a);
        input_map.bind_key("strafe_right", voxel::Key::d);
        input_map.bind_key("jump", voxel::Key::space);
        input_map.bind_key("sprint", voxel::Key::left_shift);
        input_map.bind_key("crouch", voxel::Key::left_control);
        input_map.bind_mouse_button("shoot", voxel::MouseButton::left);
        input_map.bind_key("throw_cube", voxel::Key::f);
        input_map.bind_key("reset_targets", voxel::Key::r);
        input_map.bind_key("release_mouse", voxel::Key::escape);
    }

    void start(voxel::Scene& scene) override {
        build_floor(scene);
        build_targets(scene);

        camera_ = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(90.0F, voxel::ClipRange{0.05F, 200.0F});
        player_.set_position(voxel::Vec3{0.0F, voxel_size, 4.0F});
        update_camera(camera);
        scene.set_current_camera(camera_);
        voxel::Input::get().set_mouse_mode(voxel::MouseMode::Captured);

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

    void fixed_update(voxel::Scene& scene,
                      const voxel::FixedFrameInfo& frame) override {
        player_.step(scene, frame.step_seconds);
    }

    void update(voxel::Scene& scene, const voxel::FrameInfo& frame) override {
        voxel::Input& input = voxel::Input::get();
        voxel::Camera& camera = scene.camera(camera_);

        if (input.is_action_just_pressed("release_mouse")) {
            input.set_mouse_mode(input.mouse_mode() ==
                                         voxel::MouseMode::Captured
                                     ? voxel::MouseMode::Visible
                                     : voxel::MouseMode::Captured);
        }
        if (input.mouse_mode() == voxel::MouseMode::Captured) {
            player_.add_look(input.mouse_delta());
        }
        update_camera(camera);

        if (input.is_action_just_pressed("throw_cube")) {
            throw_cube(scene, camera);
        }
        if (input.is_action_just_pressed("shoot")) {
            shoot(scene, camera);
        }
        if (input.is_action_just_pressed("reset_targets")) {
            reset_targets(scene);
        }
        static_cast<void>(frame);
    }

  private:
    void update_camera(voxel::Camera& camera) const {
        const voxel::Vec3 eye = player_.eye_position();
        camera.look_at_from(eye, eye + player_.forward());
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

    voxel::VoxelBodyHandle create_cube(voxel::Scene& scene, voxel::Vec3 center,
                                       voxel::MaterialId material_id) {
        constexpr std::uint32_t side = 6;
        constexpr float half = 0.5F * static_cast<float>(side) * voxel_size;
        voxel::Transform transform{};
        transform.origin = center - voxel::Vec3{half, half, half};
        const voxel::VoxelBodyHandle handle = scene.create_voxel_body(
            {voxel::GridDims{side, side, side}, transform,
             voxel::VoxelBodyKind::Dynamic, -1});
        voxel::VoxelGrid& grid =
            scene.voxel_grid(scene.voxel_body_grid(handle));
        grid.set_material(material_id, voxel::default_material(material_id));
        grid.fill({{0, 0, 0}, {side - 1, side - 1, side - 1}}, material_id);
        cubes_.push_back(handle);
        return handle;
    }

    void build_targets(voxel::Scene& scene) {
        constexpr voxel::MaterialId wood =
            voxel::material_band_first(voxel::MaterialType::Wood);
        constexpr voxel::MaterialId brick =
            voxel::material_band_first(voxel::MaterialType::Brick);
        constexpr voxel::MaterialId metal =
            voxel::material_band_first(voxel::MaterialType::WeakMetal);
        create_cube(scene, {-1.2F, 0.4F, 0.0F}, wood);
        create_cube(scene, {0.0F, 0.4F, 0.0F}, brick);
        create_cube(scene, {1.2F, 0.4F, 0.0F}, metal);
    }

    void throw_cube(voxel::Scene& scene, const voxel::Camera& camera) {
        constexpr voxel::MaterialId material =
            voxel::material_band_first(voxel::MaterialType::Plastic);
        const voxel::Vec3 origin = camera.position();
        const voxel::Vec3 direction = camera.forward();
        const voxel::Vec3 center = origin + direction * 1.5F;
        const voxel::VoxelBodyHandle handle =
            create_cube(scene, center, material);
        scene.rigid_body(scene.voxel_body_rigid_body(handle))
            .set_linear_velocity(direction * throw_speed);
    }

    static void shoot(voxel::Scene& scene, const voxel::Camera& camera) {
        const voxel::Vec3 direction = camera.forward();
        const voxel::RayCastQuery query{camera.position(),
                                        direction * shot_range};
        const auto hit = scene.physics().ray_cast(query);
        if (!hit || !hit->rigid_body.valid()) {
            return;
        }
        scene.rigid_body(hit->rigid_body)
            .apply_impulse(direction * shot_impulse, hit->position);
    }

    void reset_targets(voxel::Scene& scene) {
        for (const voxel::VoxelBodyHandle handle : cubes_) {
            if (scene.has_voxel_body(handle)) {
                scene.destroy_voxel_body(handle);
            }
        }
        cubes_.clear();
        build_targets(scene);
    }

    voxel::CameraHandle camera_{};
    voxel::DirectionalLightHandle sun_{};
    FpsController player_{};
    std::vector<voxel::VoxelBodyHandle> cubes_;

    static constexpr float throw_speed = 12.0F;
    static constexpr float shot_range = 100.0F;
    static constexpr float shot_impulse = 600.0F;
};

} // namespace

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.width = 1920, .height = 1080};
    return voxel::run(app, window);
}
