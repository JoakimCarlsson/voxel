#include <algorithm>
#include <cctype>
#include <chrono>
#include <fstream>
#include <sstream>
#include <string>
#include <string_view>
#include <system_error>
#include <thread>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

#ifndef VOXEL_ENGINE_SOURCE_DIR
#define VOXEL_ENGINE_SOURCE_DIR ""
#endif

namespace voxel {
namespace {

constexpr const char* state_directory_name = ".voxel-editor";

constexpr std::string_view player_source = R"SOURCE(#include <algorithm>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/behavior.hpp>
#include <voxel/component_type.hpp>
#include <voxel/engine.hpp>

namespace {

class Door final : public voxel::Behavior {
  public:
    void apply_property(std::string_view key,
                        const voxel::PropertyValue& value) override {
        if (key == "open_speed") {
            speed_ = value.number;
        }
    }

    void apply_entity(std::string_view key,
                      voxel::EntityHandle target) override {
        if (key == "panel") {
            panel_ = target;
        }
    }

    [[nodiscard]] bool validate(std::string& error) const override {
        if (!panel_.valid()) {
            error = "the door has no panel";
            return false;
        }
        return true;
    }

    void initialize() override {
        closed_ = scene().entity(panel_).transform();
    }

    void update(const voxel::FrameInfo& frame) override {
        if (!scene().has_entity(panel_)) {
            return;
        }
        open_ = std::clamp(open_ + frame.delta_seconds * speed_, 0.0F, 1.0F);
        voxel::Transform moved = closed_;
        moved.origin = closed_.origin + voxel::Vec3{0.0F, open_, 0.0F};
        scene().set_entity_transform(panel_, moved);
    }

  private:
    float speed_{1.5F};
    float open_{};
    voxel::EntityHandle panel_{};
    voxel::Transform closed_{};
};

void register_types(voxel::ComponentRegistry& registry) {
    voxel::ComponentTypeDescriptor type;
    type.key = "game.door";
    type.label = "Door";

    voxel::PropertyDescriptor speed;
    speed.key = "open_speed";
    speed.label = "Open speed";
    speed.type = voxel::PropertyType::Float;
    speed.default_value = voxel::make_float(1.5F);
    speed.minimum = 0.0F;
    speed.maximum = 10.0F;
    speed.step = 0.05F;
    type.properties.push_back(std::move(speed));

    voxel::PropertyDescriptor panel;
    panel.key = "panel";
    panel.label = "Panel";
    panel.type = voxel::PropertyType::EntityRef;
    panel.default_value = voxel::make_entity_ref(voxel::EntityReference{});
    type.properties.push_back(std::move(panel));

    registry.add_behavior(std::move(type),
                          [] { return std::make_unique<Door>(); });
}

class Game final : public voxel::App {
  public:
    void start(const voxel::AppContext&) override {}
    void update(const voxel::AppContext&, const voxel::FrameInfo&) override {}
};

} // namespace

int main(int argc, char** argv) {
    register_types(voxel::component_registry());
    const voxel::ToolingRequest tooling = voxel::run_tooling(argc, argv);
    if (tooling.handled) {
        return tooling.exit_code;
    }
    voxel::RunOptions options = voxel::parse_run_options(argc, argv);
    options.window.title = "Game";
    options.window.width = 1280;
    options.window.height = 720;
    Game game;
    return voxel::run(game, options);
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
        } else if (key == "startup_scene") {
            settings.startup_scene = value;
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
    text += "startup_scene = " + settings.startup_scene.generic_string() + "\n";
    return write_file(project_settings_path(root), text);
}

std::filesystem::path project_binary(const std::filesystem::path& root,
                                     const ProjectSettings& settings) {
    if (root.empty() || settings.game_executable.empty()) {
        return {};
    }
    return std::filesystem::absolute(root / settings.game_executable);
}

std::filesystem::path project_schema_path(const std::filesystem::path& root,
                                          const ProjectSettings& settings) {
    const std::filesystem::path binary = project_binary(root, settings);
    if (binary.empty()) {
        return {};
    }
    return binary.parent_path() / "voxel_schema.json";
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
    settings.startup_scene = "scenes/main.scene";
    if (!save_project(root, settings)) {
        return {false, "Could not write project.voxel"};
    }
    const std::filesystem::path scene = root / "scenes" / "main.scene";
    if (!std::filesystem::exists(scene, failure)) {
        try {
            static_cast<void>(save_scene(SceneAsset{}, scene));
        } catch (const std::exception& problem) {
            return {false, problem.what()};
        }
    }
    ensure_project_state_directory(root);
    return {true, name};
}

std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root,
                    const ProjectSettings& settings) {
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

    std::vector<ProjectBuildStep> steps;
    steps.push_back(std::move(configure));
    steps.push_back(std::move(compile));

    const std::filesystem::path binary = project_binary(root, settings);
    const std::filesystem::path schema = project_schema_path(root, settings);
    if (binary.empty() || schema.empty()) {
        return steps;
    }
    ProjectBuildStep export_schema;
    export_schema.process.executable = binary.generic_string();
    export_schema.process.arguments = {"--voxel-export-schema",
                                       schema.generic_string()};
    export_schema.process.working_directory = root;
    export_schema.description = "Exporting schema";
    export_schema.failure_message = "Exporting the game schema failed";
    steps.push_back(std::move(export_schema));
    return steps;
}

ProjectResult build_project(const std::filesystem::path& root,
                            const ProjectOutput& output) {
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        return {false, "This project has no CMakeLists.txt to build"};
    }
    for (const ProjectBuildStep& step :
         project_build_steps(root, load_project(root))) {
        const ProjectResult result =
            run_step(step.process, output, step.failure_message);
        if (!result.ok) {
            return result;
        }
    }
    return {true, "Project built"};
}
} // namespace voxel
