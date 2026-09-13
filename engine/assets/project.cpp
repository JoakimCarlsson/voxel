#include <algorithm>
#include <chrono>
#include <cctype>
#include <fstream>
#include <sstream>
#include <thread>
#include <string>
#include <string_view>
#include <vector>
#include <system_error>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

#ifndef VOXEL_ENGINE_SOURCE_DIR
#define VOXEL_ENGINE_SOURCE_DIR ""
#endif

namespace voxel {
namespace {

constexpr const char* state_directory_name = ".voxel-editor";

constexpr std::string_view player_source = R"SOURCE(#include <charconv>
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

    void start(voxel::Scene& scene) override {
        if (options_.scene.empty()) {
            return;
        }
        try {
            voxel::AssetLibrary assets{options_.project};
            const voxel::Prefab prefab =
                voxel::load_prefab(options_.project / options_.scene);
            voxel::PrefabInstanceConfig config;
            config.name = "Scene";
            config.activate_camera = true;
            static_cast<void>(
                voxel::instantiate_prefab(scene, assets, prefab, config));
        } catch (const std::exception&) {
        }
        scene.resolve_transforms();
    }

    void update(voxel::Scene&, const voxel::FrameInfo&) override {}

  private:
    Options options_;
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
        } else {
            // Nothing to drain, so yield instead of spinning a core flat out
            // for however long the compiler takes.
            std::this_thread::sleep_for(std::chrono::milliseconds{10});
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

std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root) {
    const std::filesystem::path build = root / "build";

    ProjectBuildStep configure;
    configure.process.executable = "cmake";
    configure.process.arguments = {"-S",
                                   root.generic_string(),
                                   "-B",
                                   build.generic_string(),
                                   "-G",
                                   "Ninja",
                                   "-DCMAKE_BUILD_TYPE=Release"};
    configure.process.working_directory = root;
    configure.description = "Configuring";
    configure.failure_message = "Configuring the project failed";

    ProjectBuildStep compile;
    compile.process.executable = "cmake";
    compile.process.arguments = {"--build", build.generic_string()};
    compile.process.working_directory = root;
    compile.description = "Compiling";
    compile.failure_message = "Building the project failed";

    return {std::move(configure), std::move(compile)};
}

ProjectResult build_project(const std::filesystem::path& root,
                            const ProjectOutput& output) {
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        return {false, "This project has no CMakeLists.txt to build"};
    }
    for (const ProjectBuildStep& step : project_build_steps(root)) {
        const ProjectResult result =
            run_step(step.process, output, step.failure_message);
        if (!result.ok) {
            return result;
        }
    }
    return {true, "Project built"};
}

} // namespace voxel
