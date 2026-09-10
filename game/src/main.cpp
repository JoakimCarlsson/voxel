#include "fps_controller.hpp"

#include <algorithm>
#include <cmath>
#include <string_view>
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
        input_map.bind_key("remove_target", voxel::Key::x);
        input_map.bind_key("toggle_targets", voxel::Key::t);
        input_map.bind_key("drop_cubes", voxel::Key::f);
        input_map.bind_key("stack_cubes", voxel::Key::g);
        input_map.bind_key("toggle_interpolation", voxel::Key::i);
    }

    void start(voxel::Scene& scene) override {
        floor_entity_ = build_floor(scene);
        targets_entity_ = scene.create_entity({"Targets"});
        build_targets(scene);

        camera_entity_ = scene.create_entity({"Camera"});
        camera_ = scene.create_camera(camera_entity_);
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(FpsController::base_fov_degrees,
                               voxel::ClipRange{0.05F, 200.0F});
        player_.set_position(voxel::Vec3{0.0F, voxel_size, 4.0F});
        player_.apply_to_camera(camera);
        scene.set_current_camera(camera_);
        voxel::Input::get().set_mouse_mode(voxel::MouseMode::Captured);

        const voxel::EntityHandle sun_entity = scene.create_entity({"Sun"});
        sun_ = scene.create_directional_light(sun_entity);
        voxel::DirectionalLight& sun = scene.directional_light(sun_);
        scene.set_entity_global_transform(
            sun_entity,
            voxel::looking_at(voxel::Vec3{}, voxel::Vec3{0.6F, -0.45F, 0.65F}));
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
        player_.update_view(frame.delta_seconds);
        player_.apply_to_camera(camera);

        if (input.is_action_just_pressed("throw_cube")) {
            throw_cube(scene, camera);
        }
        if (input.is_action_just_pressed("shoot")) {
            shoot(scene, camera);
        }
        if (input.is_action_just_pressed("reset_targets")) {
            reset_targets(scene);
        }
        if (input.is_action_just_pressed("remove_target")) {
            remove_target(scene, camera, input.mouse_position_ndc(),
                          frame.aspect_ratio);
        }
        if (input.is_action_just_pressed("toggle_targets")) {
            scene.set_entity_active(targets_entity_,
                                    !scene.is_entity_active(targets_entity_));
        }
        if (input.is_action_just_pressed("drop_cubes")) {
            drop_cubes(scene);
        }
        if (input.is_action_just_pressed("stack_cubes")) {
            stack_cubes(scene);
        }
        if (input.is_action_just_pressed("toggle_interpolation")) {
            scene.set_transform_interpolation(!scene.transform_interpolation());
        }
    }

  private:
    static voxel::EntityHandle build_floor(voxel::Scene& scene) {
        voxel::Transform floor_transform{};
        floor_transform.origin = {-floor_half, 0.0F, -floor_half};
        const voxel::EntityHandle floor_entity =
            scene.create_entity({"Floor", floor_transform});
        const voxel::VoxelGridHandle handle = scene.create_voxel_grid(
            floor_entity, voxel::GridDims{floor_voxels, 1, floor_voxels});
        voxel::VoxelGrid& grid = scene.voxel_grid(handle);
        voxel::Material floor = voxel::default_material(floor_material);
        floor.color = voxel::Color{0.55F, 0.55F, 0.58F};
        grid.set_material(floor_material, floor);
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                  voxel::VoxelCoord{floor_voxels - 1, 0,
                                                    floor_voxels - 1}},
                  floor_material);

        const voxel::StaticBodyHandle ground =
            scene.create_static_body(floor_entity);
        voxel::BoxShape slab{};
        slab.half_extents =
            voxel::Vec3{floor_half, 0.5F * voxel_size, floor_half};
        slab.transform.origin =
            voxel::Vec3{floor_half, 0.5F * voxel_size, floor_half};
        scene.static_body(ground).add_box(slab);
        return floor_entity;
    }

    voxel::EntityHandle create_cube(voxel::Scene& scene, voxel::Vec3 center,
                                    voxel::MaterialId material_id,
                                    voxel::EntityHandle parent) {
        constexpr std::uint32_t side = 6;
        constexpr float half = 0.5F * static_cast<float>(side) * voxel_size;
        voxel::Transform transform{};
        transform.origin = center - voxel::Vec3{half, half, half};
        const voxel::EntityHandle entity = scene.create_entity(
            {"Cube" + std::to_string(++cube_name_), transform, parent});
        const voxel::VoxelBodyHandle handle =
            scene.create_voxel_body(entity, {voxel::GridDims{side, side, side},
                                             {},
                                             voxel::VoxelBodyKind::Dynamic,
                                             -1});
        voxel::VoxelGrid& grid =
            scene.voxel_grid(scene.voxel_body_grid(handle));
        grid.set_material(material_id, voxel::default_material(material_id));
        grid.fill({{0, 0, 0}, {side - 1, side - 1, side - 1}}, material_id);
        return entity;
    }

    void create_target(voxel::Scene& scene, voxel::Vec3 center,
                       voxel::MaterialId material_id) {
        scene.add_entity_to_group(
            create_cube(scene, center, material_id, targets_entity_),
            target_group);
    }

    void build_targets(voxel::Scene& scene) {
        constexpr voxel::MaterialId wood =
            voxel::material_band_first(voxel::MaterialType::Wood);
        constexpr voxel::MaterialId brick =
            voxel::material_band_first(voxel::MaterialType::Brick);
        constexpr voxel::MaterialId metal =
            voxel::material_band_first(voxel::MaterialType::WeakMetal);
        create_target(scene, {-1.2F, 0.4F, 0.0F}, wood);
        create_target(scene, {0.0F, 0.4F, 0.0F}, brick);
        create_target(scene, {1.2F, 0.4F, 0.0F}, metal);
    }

    void drop_cubes(voxel::Scene& scene) {
        constexpr voxel::MaterialId material =
            voxel::material_band_first(voxel::MaterialType::Unbreakable);
        for (std::uint32_t i = 0; i < drop_cube_count; ++i) {
            const float lane =
                (static_cast<float>(i) - 0.5F * (drop_cube_count - 1)) *
                drop_cube_spacing;
            static_cast<void>(create_cube(
                scene,
                voxel::Vec3{lane, drop_height + static_cast<float>(i) * 0.35F,
                            -1.6F},
                material, voxel::EntityHandle{}));
        }
    }

    void stack_cubes(voxel::Scene& scene) {
        constexpr voxel::MaterialId material =
            voxel::material_band_first(voxel::MaterialType::Unbreakable);
        constexpr float side = 6.0F * voxel_size;
        for (std::uint32_t i = 0; i < stack_cube_count; ++i) {
            static_cast<void>(create_cube(
                scene,
                voxel::Vec3{2.4F, 0.5F * side + static_cast<float>(i) * side,
                            1.6F},
                material, voxel::EntityHandle{}));
        }
    }

    void throw_cube(voxel::Scene& scene, const voxel::Camera& camera) {
        constexpr voxel::MaterialId material =
            voxel::material_band_first(voxel::MaterialType::Plastic);
        const voxel::Vec3 origin = camera.position();
        const voxel::Vec3 direction = camera.forward();
        const voxel::Vec3 center = origin + direction * 1.5F;
        const voxel::EntityHandle entity =
            create_cube(scene, center, material, voxel::EntityHandle{});
        scene.rigid_body(scene.find_rigid_body(entity))
            .set_linear_velocity(direction * throw_speed);
    }

    static void shoot(voxel::Scene& scene, const voxel::Camera& camera) {
        const voxel::Vec3 direction = camera.forward();
        const voxel::RayCastQuery query{camera.position(),
                                        direction * shot_range};
        const auto hit = scene.ray_cast(query);
        if (!hit || !hit->physics.rigid_body.valid()) {
            return;
        }
        scene.rigid_body(hit->physics.rigid_body)
            .apply_impulse(direction * shot_impulse, hit->physics.position);
    }

    void remove_target(voxel::Scene& scene, const voxel::Camera& camera,
                       voxel::Vec2 pointer, float aspect) const {
        const voxel::Vec3 direction =
            camera.project_ray_normal(pointer, aspect);
        const voxel::RayCastQuery query{
            camera.project_ray_origin(pointer, aspect), direction * shot_range};
        const auto hit = scene.ray_cast(query);
        if (!hit || !scene.has_entity(hit->entity) ||
            hit->entity == floor_entity_) {
            return;
        }
        scene.queue_destroy_entity(hit->entity);
    }

    void reset_targets(voxel::Scene& scene) {
        const std::vector<voxel::EntityHandle> targets(
            scene.group_entities(target_group).begin(),
            scene.group_entities(target_group).end());
        for (const voxel::EntityHandle entity : targets) {
            scene.queue_destroy_entity(entity);
        }
        scene.set_entity_active(targets_entity_, true);
        build_targets(scene);
    }

    voxel::CameraHandle camera_{};
    voxel::EntityHandle camera_entity_{};
    voxel::EntityHandle floor_entity_{};
    voxel::EntityHandle targets_entity_{};
    voxel::DirectionalLightHandle sun_{};
    FpsController player_{};
    std::uint64_t cube_name_{};

    static constexpr std::string_view target_group = "targets";

    static constexpr float throw_speed = 12.0F;
    static constexpr std::uint32_t drop_cube_count = 5;
    static constexpr std::uint32_t stack_cube_count = 6;
    static constexpr float drop_cube_spacing = 0.9F;
    static constexpr float drop_height = 2.2F;
    static constexpr float shot_range = 100.0F;
    static constexpr float shot_impulse = 600.0F;
};

} // namespace

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.width = 1920, .height = 1080};
    return voxel::run(app, window);
}
