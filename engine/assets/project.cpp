#include <algorithm>
#include <cctype>
#include <fstream>
#include <sstream>
#include <string>
#include <string_view>
#include <system_error>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

#ifndef VOXEL_ENGINE_SOURCE_DIR
#define VOXEL_ENGINE_SOURCE_DIR ""
#endif

namespace voxel {
namespace {

constexpr const char* state_directory_name = ".voxel-editor";

constexpr std::string_view player_source = R"SOURCE(#include <algorithm>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <exception>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/engine.hpp>
#include <voxel/prefab_file.hpp>
#include <voxel/prefab_instance.hpp>

namespace {

struct Options {
    std::filesystem::path project;
    std::string scene;
    std::uintptr_t embed_handle{};
};

[[nodiscard]] Options read_options(int argc, char** argv) {
    const std::span<char*> values{argv, static_cast<std::size_t>(argc)};
    Options options;
    for (std::size_t index = 1; index + 1 < values.size(); ++index) {
        const std::string_view name{values[index]};
        const std::string_view value{values[index + 1]};
        if (name == "--project") {
            options.project = value;
        } else if (name == "--scene") {
            options.scene = value;
        } else if (name == "--wid") {
            std::uintptr_t handle = 0;
            const std::from_chars_result parsed = std::from_chars(
                value.data(), value.data() + value.size(), handle);
            if (parsed.ec == std::errc{}) {
                options.embed_handle = handle;
            }
        }
    }
    if (options.project.empty()) {
        options.project = std::filesystem::current_path();
    }
    return options;
}

class Game final : public voxel::App {
  public:
    explicit Game(Options options) : options_{std::move(options)} {}

    void configure_input(voxel::InputMap& input_map) override {
        input_map.bind_key("forward", voxel::Key::w);
        input_map.bind_key("back", voxel::Key::s);
        input_map.bind_key("left", voxel::Key::a);
        input_map.bind_key("right", voxel::Key::d);
        input_map.bind_key("up", voxel::Key::e);
        input_map.bind_key("down", voxel::Key::q);
        input_map.bind_key("sprint", voxel::Key::left_shift);
        input_map.bind_key("quit", voxel::Key::escape);
        input_map.bind_mouse_button("look", voxel::MouseButton::right);
    }

    void start(voxel::Scene& scene) override {
        camera_ = scene.create_camera();
        scene.camera(camera_).set_perspective(
            65.0F, voxel::ClipRange{0.05F, 500.0F});
        scene.set_current_camera(camera_);

        voxel::Environment& environment = scene.environment();
        environment.set_background_mode(voxel::BackgroundMode::Sky);
        environment.set_ambient_source(voxel::AmbientSource::Sky);
        environment.set_exposure(0.8F);
        environment.set_tonemapper(voxel::Tonemapper::Aces);

        bool lit = false;
        if (!options_.scene.empty()) {
            try {
                voxel::AssetLibrary assets{options_.project};
                const voxel::Prefab prefab =
                    voxel::load_prefab(options_.project / options_.scene);
                voxel::PrefabInstanceConfig config;
                config.name = "Scene";
                const voxel::PrefabInstance instance =
                    voxel::instantiate_prefab(scene, assets, prefab, config);
                lit = !instance.directional_lights.empty() ||
                      !instance.point_lights.empty() ||
                      !instance.spot_lights.empty();
            } catch (const std::exception&) {
                lit = false;
            }
        }
        if (!lit) {
            const voxel::DirectionalLightHandle sun =
                scene.create_directional_light();
            voxel::DirectionalLight& light = scene.directional_light(sun);
            light.look_at_from(voxel::Vec3{6.0F, 9.0F, 5.0F}, voxel::Vec3{});
            light.set_energy(1.2F);
        }

        scene.resolve_transforms();
        frame(scene);
    }

    void update(voxel::Scene& scene, const voxel::FrameInfo& info) override {
        voxel::Input& input = voxel::Input::get();
        if (input.is_action_just_pressed("quit")) {
            voxel::request_quit();
        }
        if (input.is_action_pressed("look")) {
            const voxel::Vec2 delta = input.mouse_delta();
            yaw_ -= delta.x * 0.005F;
            pitch_ = std::clamp(pitch_ + (delta.y * 0.005F), -1.5F, 1.5F);
        }
        distance_ = std::clamp(
            distance_ * std::exp(-input.mouse_wheel().y * 0.12F), 0.5F, 400.0F);

        voxel::Camera& camera = scene.camera(camera_);
        const float cos_pitch = std::cos(pitch_);
        const voxel::Vec3 offset{std::sin(yaw_) * cos_pitch, std::sin(pitch_),
                                 std::cos(yaw_) * cos_pitch};
        camera.look_at_from(target_ + (offset * distance_), target_);

        const voxel::Vec3 move{input.get_axis("left", "right"),
                               input.get_axis("down", "up"),
                               input.get_axis("back", "forward")};
        const float speed = 6.0F *
                            (input.is_action_pressed("sprint") ? 3.0F : 1.0F) *
                            info.delta_seconds;
        target_ = target_ + (camera.right() * (move.x * speed)) +
                  (voxel::world_up * (move.y * speed)) +
                  (camera.forward() * (move.z * speed));
    }

  private:
    void frame(const voxel::Scene& scene) {
        bool any = false;
        voxel::Aabb bounds{};
        for (const voxel::VoxelGridHandle handle : scene.voxel_grids()) {
            const voxel::VoxelGrid& grid = scene.voxel_grid(handle);
            const voxel::GridDims dims = grid.dims();
            const float size = voxel::VoxelGrid::voxel_size_meters;
            const voxel::Vec3 extent{static_cast<float>(dims.x) * size,
                                     static_cast<float>(dims.y) * size,
                                     static_cast<float>(dims.z) * size};
            const voxel::Aabb box{grid.origin(), grid.origin() + extent};
            bounds = any ? voxel::merge(bounds, box) : box;
            any = true;
        }
        if (!any) {
            return;
        }
        target_ = voxel::center(bounds);
        distance_ =
            std::max(voxel::length(bounds.max - bounds.min) * 0.8F, 2.0F);
    }

    Options options_;
    voxel::CameraHandle camera_{};
    voxel::Vec3 target_{};
    float distance_{8.0F};
    float yaw_{0.6F};
    float pitch_{0.4F};
};

} // namespace

int main(int argc, char** argv) {
    try {
        Options options = read_options(argc, argv);
        const std::uintptr_t embed = options.embed_handle;
        Game game{std::move(options)};
        const voxel::WindowConfig window{.title = "Game",
                                         .width = 1280,
                                         .height = 720,
                                         .embed_handle = embed};
        return voxel::run(game, window);
    } catch (const std::exception&) {
        return 1;
    }
}
)SOURCE";

[[nodiscard]] std::string sanitized(std::string_view name) {
    std::string value;
    for (const char character : name) {
        const auto raw = static_cast<unsigned char>(character);
        value.push_back(std::isalnum(raw) != 0 ? character : '_');
    }
    if (value.empty() || std::isdigit(static_cast<unsigned char>(value[0]))) {
        value.insert(value.begin(), 'p');
    }
    return value;
}

bool write_file(const std::filesystem::path& path, std::string_view text) {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream stream{path, std::ios::binary | std::ios::trunc};
    if (!stream) {
        return false;
    }
    stream.write(text.data(), static_cast<std::streamsize>(text.size()));
    return stream.good();
}

[[nodiscard]] std::string read_file(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return {};
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    return buffer.str();
}

[[nodiscard]] std::string_view trim(std::string_view value) noexcept {
    while (!value.empty() && (value.front() == ' ' || value.front() == '\t' ||
                              value.front() == '\r')) {
        value.remove_prefix(1);
    }
    while (!value.empty() && (value.back() == ' ' || value.back() == '\t' ||
                              value.back() == '\r')) {
        value.remove_suffix(1);
    }
    return value;
}

[[nodiscard]] ProjectResult run_step(const ProcessConfig& config,
                                     const ProjectOutput& output,
                                     std::string_view failure_message) {
    Process process{config};
    if (!process.started()) {
        return {false, std::string{failure_message} + ": " + process.error()};
    }
    while (process.running()) {
        const std::string chunk = process.take_output();
        if (!chunk.empty() && output) {
            output(chunk);
        }
    }
    const std::string tail = process.take_output();
    if (!tail.empty() && output) {
        output(tail);
    }
    if (process.exit_code().value_or(1) != 0) {
        return {false, std::string{failure_message}};
    }
    return {true, {}};
}

} // namespace

std::filesystem::path project_settings_path(const std::filesystem::path& root) {
    return root / "project.voxel";
}

std::filesystem::path
project_state_directory(const std::filesystem::path& root) {
    return root / state_directory_name;
}

std::filesystem::path project_state_path(const std::filesystem::path& root) {
    return project_state_directory(root) / "state.ini";
}

void ensure_project_state_directory(const std::filesystem::path& root) {
    const std::filesystem::path directory = project_state_directory(root);
    std::error_code failure;
    std::filesystem::create_directories(directory, failure);
    const std::filesystem::path ignore = directory / ".gitignore";
    if (std::filesystem::exists(ignore, failure)) {
        return;
    }
    static_cast<void>(write_file(ignore, "*\n"));
}

bool is_project(const std::filesystem::path& root) {
    std::error_code failure;
    return std::filesystem::exists(project_settings_path(root), failure);
}

ProjectSettings load_project(const std::filesystem::path& root) {
    ProjectSettings settings;
    settings.name = root.filename().string();
    const std::string text = read_file(project_settings_path(root));
    std::size_t start = 0;
    while (start < text.size()) {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos) {
            end = text.size();
        }
        const std::string_view line =
            trim(std::string_view{text}.substr(start, end - start));
        start = end + 1;
        if (line.empty() || line.front() == '#') {
            continue;
        }
        const std::size_t equals = line.find('=');
        if (equals == std::string_view::npos) {
            continue;
        }
        const std::string_view key = trim(line.substr(0, equals));
        const std::string_view value = trim(line.substr(equals + 1));
        if (key == "name") {
            settings.name = value;
        } else if (key == "game_executable") {
            settings.game_executable = value;
        } else if (key == "game_arguments") {
            settings.game_arguments = value;
        } else if (key == "asset_root") {
            settings.asset_root = value.empty() ? "." : value;
        }
    }
    if (settings.name.empty()) {
        settings.name = root.filename().string();
    }
    return settings;
}

bool save_project(const std::filesystem::path& root,
                  const ProjectSettings& settings) {
    std::string text;
    text += "asset_root = " + settings.asset_root.generic_string() + "\n";
    text += "game_arguments = " + settings.game_arguments + "\n";
    text +=
        "game_executable = " + settings.game_executable.generic_string() + "\n";
    text += "name = " + settings.name + "\n";
    return write_file(project_settings_path(root), text);
}

std::filesystem::path project_binary(const std::filesystem::path& root,
                                     const ProjectSettings& settings) {
    if (root.empty() || settings.game_executable.empty()) {
        return {};
    }
    return std::filesystem::absolute(root / settings.game_executable);
}

ProjectResult create_project(const std::filesystem::path& root) {
    std::error_code failure;
    std::filesystem::create_directories(root, failure);
    if (failure) {
        return {false, "Could not create " + root.string()};
    }
    std::filesystem::create_directories(root / "vox", failure);
    std::filesystem::create_directories(root / "scenes", failure);

    const std::filesystem::path engine{VOXEL_ENGINE_SOURCE_DIR};
    if (engine.empty()) {
        return {false, "This build has no engine source path compiled in"};
    }

    const std::string name = root.filename().string();
    const std::string target = sanitized(name);
    const std::string engine_dir = engine.generic_string();

    std::string lists;
    lists += "cmake_minimum_required(VERSION 3.25)\n\n";
    lists += "project(" + target + " LANGUAGES C CXX)\n\n";
    lists += "set(VOXEL_ENGINE_DIR \"" + engine_dir +
             "\"\n    CACHE PATH \"Voxel engine source directory\")\n\n";
    lists += "add_subdirectory(\"${VOXEL_ENGINE_DIR}\"\n";
    lists += "                 \"${CMAKE_BINARY_DIR}/voxel-engine\")\n\n";
    lists += "add_executable(" + target + " src/main.cpp)\n";
    lists += "target_link_libraries(" + target + " PRIVATE voxel::engine)\n";
    lists += "target_compile_features(" + target + " PRIVATE cxx_std_23)\n";
    lists +=
        "set_target_properties(" + target + " PROPERTIES CXX_EXTENSIONS OFF)\n";

    if (!write_file(root / "CMakeLists.txt", lists)) {
        return {false, "Could not write CMakeLists.txt"};
    }
    if (!write_file(root / "src" / "main.cpp", player_source)) {
        return {false, "Could not write src/main.cpp"};
    }

    ProjectSettings settings;
    settings.name = name;
    settings.asset_root = ".";
    settings.game_executable =
        std::filesystem::path{"build"} / (target + ".exe");
    if (!save_project(root, settings)) {
        return {false, "Could not write project.voxel"};
    }
    ensure_project_state_directory(root);
    return {true, name};
}

ProjectResult build_project(const std::filesystem::path& root,
                            const ProjectOutput& output) {
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        return {false, "This project has no CMakeLists.txt to build"};
    }
    const std::filesystem::path build = root / "build";

    ProcessConfig configure;
    configure.executable = "cmake";
    configure.arguments = {"-S",
                           root.generic_string(),
                           "-B",
                           build.generic_string(),
                           "-G",
                           "Ninja",
                           "-DCMAKE_BUILD_TYPE=Release"};
    configure.working_directory = root;
    ProjectResult configured =
        run_step(configure, output, "Configuring the project failed");
    if (!configured.ok) {
        return configured;
    }

    ProcessConfig compile;
    compile.executable = "cmake";
    compile.arguments = {"--build", build.generic_string()};
    compile.working_directory = root;
    ProjectResult compiled =
        run_step(compile, output, "Building the project failed");
    if (!compiled.ok) {
        return compiled;
    }
    return {true, "Project built"};
}

} // namespace voxel
