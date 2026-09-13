#include "player/player_app.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>
#include <voxel/prefab_file.hpp>
#include <voxel/prefab_instance.hpp>

namespace voxel::editor {
namespace {

constexpr float look_radians_per_pixel = 0.005F;
constexpr float pitch_limit = 1.5F;
constexpr float move_metres_per_second = 6.0F;
constexpr float zoom_per_notch = 0.12F;
constexpr float minimum_distance = 0.5F;
constexpr float maximum_distance = 400.0F;
constexpr float frame_margin = 1.6F;

} // namespace

PlayerApp::PlayerApp(PlayerOptions options) : options_{std::move(options)} {}

PlayerApp::~PlayerApp() = default;

void PlayerApp::configure_input(InputMap& input_map) {
    input_map.bind_key("move_forward", Key::w);
    input_map.bind_key("move_back", Key::s);
    input_map.bind_key("move_left", Key::a);
    input_map.bind_key("move_right", Key::d);
    input_map.bind_key("move_up", Key::e);
    input_map.bind_key("move_down", Key::q);
    input_map.bind_key("sprint", Key::left_shift);
    input_map.bind_key("quit", Key::escape);
    input_map.bind_mouse_button("look", MouseButton::right);
}

void PlayerApp::start(Scene& scene) {
    camera_ = scene.create_camera();
    Camera& camera = scene.camera(camera_);
    camera.set_perspective(65.0F, ClipRange{0.05F, 500.0F});
    scene.set_current_camera(camera_);

    Environment& environment = scene.environment();
    environment.set_background_mode(BackgroundMode::Sky);
    environment.set_ambient_source(AmbientSource::Sky);
    environment.set_ambient_occlusion_enabled(true);
    environment.set_exposure(0.8F);
    environment.set_tonemapper(Tonemapper::Aces);

    assets_ = std::make_unique<AssetLibrary>(options_.project);
    bool loaded = false;
    try {
        const Prefab prefab = load_prefab(options_.project / options_.scene);
        PrefabInstanceConfig config;
        config.name = "Scene";
        const PrefabInstance instance =
            instantiate_prefab(scene, *assets_, prefab, config);
        loaded = !instance.directional_lights.empty() ||
                 !instance.point_lights.empty() ||
                 !instance.spot_lights.empty();
    } catch (const std::exception&) {
        loaded = false;
    }

    if (!loaded) {
        const DirectionalLightHandle sun = scene.create_directional_light();
        DirectionalLight& light = scene.directional_light(sun);
        light.look_at_from(Vec3{6.0F, 9.0F, 5.0F}, Vec3{});
        light.set_color(Color{1.0F, 0.96F, 0.9F});
        light.set_energy(1.2F);
        light.set_angular_size(1.5F);
    }

    scene.resolve_transforms();
    frame_scene(scene);
}

void PlayerApp::frame_scene(const Scene& scene) {
    bool any = false;
    Aabb bounds{};
    for (const VoxelGridHandle handle : scene.voxel_grids()) {
        const VoxelGrid& grid = scene.voxel_grid(handle);
        const GridDims dims = grid.dims();
        const float size = VoxelGrid::voxel_size_meters;
        const Vec3 extent{static_cast<float>(dims.x) * size,
                          static_cast<float>(dims.y) * size,
                          static_cast<float>(dims.z) * size};
        const Vec3 origin = grid.origin();
        const Aabb box{origin, origin + extent};
        bounds = any ? merge(bounds, box) : box;
        any = true;
    }
    if (!any) {
        target_ = Vec3{0.0F, 1.0F, 0.0F};
        distance_ = 8.0F;
        return;
    }
    target_ = center(bounds);
    const float radius = std::max(length(bounds.max - bounds.min) * 0.5F, 1.0F);
    distance_ = std::clamp(radius * frame_margin, minimum_distance,
                           maximum_distance);
    yaw_ = radians(35.0F);
    pitch_ = radians(22.0F);
}

void PlayerApp::update(Scene& scene, const FrameInfo& frame) {
    Input& input = Input::get();
    if (input.is_action_just_pressed("quit")) {
        request_quit();
    }

    const bool looking = input.is_action_pressed("look");
    if (looking) {
        const Vec2 delta = input.mouse_delta();
        yaw_ -= delta.x * look_radians_per_pixel;
        pitch_ = std::clamp(pitch_ + (delta.y * look_radians_per_pixel),
                            -pitch_limit, pitch_limit);
    }
    distance_ = std::clamp(
        distance_ * std::exp(-input.mouse_wheel().y * zoom_per_notch),
        minimum_distance, maximum_distance);

    Camera& camera = scene.camera(camera_);
    const float cos_pitch = std::cos(pitch_);
    const Vec3 offset{std::sin(yaw_) * cos_pitch, std::sin(pitch_),
                      std::cos(yaw_) * cos_pitch};
    camera.look_at_from(target_ + (offset * distance_), target_);

    const Vec3 move{input.get_axis("move_left", "move_right"),
                    input.get_axis("move_down", "move_up"),
                    input.get_axis("move_back", "move_forward")};
    if (move.x != 0.0F || move.y != 0.0F || move.z != 0.0F) {
        const float speed = move_metres_per_second *
                            (input.is_action_pressed("sprint") ? 3.0F : 1.0F) *
                            frame.delta_seconds;
        target_ = target_ + (camera.right() * (move.x * speed)) +
                  (world_up * (move.y * speed)) +
                  (camera.forward() * (move.z * speed));
    }
}

} // namespace voxel::editor
