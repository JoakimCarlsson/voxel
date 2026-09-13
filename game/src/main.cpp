#include "fps_controller.hpp"
#include "orbit_controller.hpp"

#include <SDL3/SDL_log.h>
#include <algorithm>
#include <charconv>
#include <exception>
#include <filesystem>
#include <cstdint>
#include <span>
#include <string_view>
#include <vector>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/engine.hpp>
#include <voxel/prefab_file.hpp>
#include <voxel/prefab_instance.hpp>
#include <voxel/scene_debug.hpp>

#ifdef VOXEL_IMGUI
#include <imgui.h>
#endif

namespace {

constexpr voxel::MaterialId floor_material =
    voxel::material_band_first(voxel::MaterialType::Concrete);

constexpr float voxel_size = voxel::VoxelGrid::voxel_size_meters;
constexpr std::uint32_t floor_voxels = 128;
constexpr float floor_half = 0.5F * floor_voxels * voxel_size;
constexpr float floor_top = voxel_size;

struct LaunchOptions {
    std::filesystem::path project;
    std::string scene;
    std::uintptr_t embed_handle{};
};

class DemoApp final : public voxel::App {
  public:
    explicit DemoApp(LaunchOptions options) : options_{std::move(options)} {}

    void configure_input(voxel::InputMap& input_map) override {
        input_map.bind_key("move_forward", voxel::Key::w);
        input_map.bind_key("move_back", voxel::Key::s);
        input_map.bind_key("strafe_left", voxel::Key::a);
        input_map.bind_key("strafe_right", voxel::Key::d);
        input_map.bind_key("jump", voxel::Key::space);
        input_map.bind_key("sprint", voxel::Key::left_shift);
        input_map.bind_key("crouch", voxel::Key::left_control);
        input_map.bind_mouse_button("shoot", voxel::MouseButton::left);
        input_map.bind_key("release_mouse", voxel::Key::escape);
        input_map.bind_key("remove_target", voxel::Key::x);
        input_map.bind_key("toggle_interpolation", voxel::Key::i);
        input_map.bind_key("toggle_camera_mode", voxel::Key::c);
        input_map.bind_mouse_button("pan_camera", voxel::MouseButton::right);
        input_map.bind_mouse_button("orbit_camera", voxel::MouseButton::middle);
    }

    void start(voxel::Scene& scene) override {
        if (!load_scene(scene)) {
            floor_entity_ = build_floor(scene);
        }
        camera_entity_ = scene.create_entity({"Camera"});
        camera_ = scene.create_camera(camera_entity_);
        voxel::Camera& camera = scene.camera(camera_);
        camera.set_perspective(OrbitController::base_fov_degrees,
                               voxel::ClipRange{0.05F, 200.0F});
        player_.set_position(voxel::Vec3{0.0F, voxel_size, 4.0F});
        orbit_.apply_to_camera(camera);
        scene.set_current_camera(camera_);
        voxel::Input::get().set_mouse_mode(voxel::MouseMode::Visible);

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
        if (!orbit_mode_) {
            player_.step(scene, frame.step_seconds);
        }
    }

    void update(voxel::Scene& scene, const voxel::FrameInfo& frame) override {
        voxel::Input& input = voxel::Input::get();
        voxel::Camera& camera = scene.camera(camera_);

        if (input.is_action_just_pressed("toggle_camera_mode")) {
            set_orbit_mode(camera, !orbit_mode_);
        }

        if (orbit_mode_) {
            orbit_.update(camera);
            orbit_.apply_to_camera(camera);
        } else {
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
            player_.apply_to_camera(camera, frame.physics_alpha);
        }

        const voxel::Vec2 pointer = input.mouse_position_ndc();
        if (input.is_action_just_pressed("shoot")) {
            shoot(scene, camera, pointer, frame.aspect_ratio);
        }
        if (input.is_action_just_pressed("remove_target")) {
            remove_target(scene, camera, pointer, frame.aspect_ratio);
        }
        if (input.is_action_just_pressed("toggle_interpolation")) {
            scene.set_transform_interpolation(!scene.transform_interpolation());
        }
    }

#ifdef VOXEL_IMGUI
    [[nodiscard]] bool has_debug_ui() const override {
        return true;
    }

    void debug_ui(voxel::Scene& scene) override {
        ImGui::SeparatorText("Spawn");
        ImGui::SliderFloat("size", &spawn_half_extent_, 0.05F, 1.0F, "%.2f m");
        ImGui::SliderFloat("height", &spawn_height_, 0.0F, 30.0F, "%.1f m");
        ImGui::SliderInt("count", &spawn_count_, 1, 400);
        const auto band_count = static_cast<int>(voxel::material_bands.size());
        spawn_band_ = std::clamp(spawn_band_, 0, band_count - 1);
        const voxel::MaterialType spawn_type =
            voxel::material_bands[static_cast<std::size_t>(spawn_band_)].type;
        if (ImGui::BeginCombo("material",
                              voxel::material_type_name(spawn_type))) {
            for (int band = 0; band < band_count; ++band) {
                const voxel::MaterialType type =
                    voxel::material_bands[static_cast<std::size_t>(band)].type;
                if (ImGui::Selectable(voxel::material_type_name(type),
                                      band == spawn_band_)) {
                    spawn_band_ = band;
                }
            }
            ImGui::EndCombo();
        }

        voxel::CrateSpawn spawn{};
        spawn.base = voxel::Vec3{spawn_origin_, floor_top + spawn_height_,
                                 spawn_origin_};
        spawn.half_extent = spawn_half_extent_;
        spawn.material = voxel::material_band_first(spawn_type);
        if (ImGui::Button("crate")) {
            spawn.count = 1;
            static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
        }
        ImGui::SameLine();
        if (ImGui::Button("column")) {
            spawn.count = static_cast<std::uint32_t>(spawn_count_);
            static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
        }
        ImGui::SameLine();
        if (ImGui::Button("pyramid")) {
            spawn.count = static_cast<std::uint32_t>(
                std::min(spawn_count_, max_pyramid_base));
            static_cast<void>(voxel::spawn_debug_crate_pyramid(scene, spawn));
        }
        ImGui::SameLine();
        if (ImGui::Button("clear")) {
            const std::vector<voxel::RigidBodyHandle> bodies(
                scene.rigid_bodies().begin(), scene.rigid_bodies().end());
            for (const voxel::RigidBodyHandle handle : bodies) {
                scene.destroy_rigid_body(handle);
            }
        }
    }
#endif

  private:
    void set_orbit_mode(voxel::Camera& camera, bool orbit) {
        orbit_mode_ = orbit;
        voxel::Input& input = voxel::Input::get();
        if (orbit_mode_) {
            input.set_mouse_mode(voxel::MouseMode::Visible);
            orbit_.apply_to_camera(camera);
        } else {
            input.set_mouse_mode(voxel::MouseMode::Captured);
            player_.apply_to_camera(camera);
        }
    }

    [[nodiscard]] bool load_scene(voxel::Scene& scene) const {
        if (options_.scene.empty()) {
            return false;
        }
        try {
            voxel::AssetLibrary assets{options_.project};
            const voxel::Prefab prefab =
                voxel::load_prefab(options_.project / options_.scene);
            voxel::PrefabInstanceConfig config;
            config.name = "Scene";
            static_cast<void>(
                voxel::instantiate_prefab(scene, assets, prefab, config));
            return true;
        } catch (const std::exception& error) {
            SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
            return false;
        }
    }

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

    void shoot(voxel::Scene& scene, const voxel::Camera& camera,
               voxel::Vec2 pointer, float aspect) const {
        const voxel::Vec3 direction =
            orbit_mode_ ? camera.project_ray_normal(pointer, aspect)
                        : camera.forward();
        const voxel::Vec3 origin =
            orbit_mode_ ? camera.project_ray_origin(pointer, aspect)
                        : camera.position();
        const voxel::RayCastQuery query{origin, direction * shot_range};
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

    LaunchOptions options_;
    voxel::CameraHandle camera_{};
    voxel::EntityHandle camera_entity_{};
    voxel::EntityHandle floor_entity_{};
    voxel::DirectionalLightHandle sun_{};
    FpsController player_{};
    OrbitController orbit_{};
    bool orbit_mode_{true};

#ifdef VOXEL_IMGUI
    float spawn_half_extent_{0.15F};
    float spawn_height_{};
    float spawn_origin_{};
    int spawn_count_{10};
    int spawn_band_{5};

    static constexpr int max_pyramid_base = 20;
#endif

    static constexpr float shot_range = 100.0F;
    static constexpr float shot_impulse = 600.0F;
};

[[nodiscard]] LaunchOptions read_options(int argc, char** argv) {
    const std::span<char*> arguments{argv, static_cast<std::size_t>(argc)};
    LaunchOptions options;
    for (std::size_t index = 1; index + 1 < arguments.size(); ++index) {
        const std::string_view name{arguments[index]};
        const std::string_view value{arguments[index + 1]};
        if (name == "--wid") {
            std::uintptr_t handle = 0;
            const std::from_chars_result parsed = std::from_chars(
                value.data(), value.data() + value.size(), handle);
            if (parsed.ec == std::errc{}) {
                options.embed_handle = handle;
            }
        } else if (name == "--project") {
            options.project = value;
        } else if (name == "--scene") {
            options.scene = value;
        }
    }
    if (options.project.empty()) {
        options.project = std::filesystem::current_path();
    }
    return options;
}

} // namespace

int main(int argc, char** argv) {
    try {
        LaunchOptions options = read_options(argc, argv);
        const std::uintptr_t embed = options.embed_handle;
        DemoApp app{std::move(options)};
        const voxel::WindowConfig window{
            .width = 1920, .height = 1080, .embed_handle = embed};
        return voxel::run(app, window);
    } catch (const std::exception& error) {
        SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
        return 1;
    }
}
