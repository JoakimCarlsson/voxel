#pragma once

#include <filesystem>
#include <functional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/process.hpp>

namespace voxel {

/** @brief The contents of a project's project.voxel file. */
struct ProjectSettings {
    std::string name{"Untitled Project"};
    std::filesystem::path game_executable;
    std::string game_arguments;
    std::filesystem::path asset_root{"."};
    std::filesystem::path startup_scene;
    int viewport_width{1280};
    int viewport_height{720};
};

/** @brief Success flag with a message that is a result or an error. */
struct ProjectResult {
    bool ok{false};
    std::string message;
};

/** @brief Receives lines of output from a running build step. */
using ProjectOutput = std::function<void(std::string_view)>;

/** @return The path of the project's project.voxel file. */
[[nodiscard]] std::filesystem::path
project_settings_path(const std::filesystem::path& root);
/** @return The directory holding per-project editor state. */
[[nodiscard]] std::filesystem::path
project_state_directory(const std::filesystem::path& root);
/** @return The path of the per-project editor state file. */
[[nodiscard]] std::filesystem::path
project_state_path(const std::filesystem::path& root);
/** @brief Creates the state directory with a .gitignore that ignores its
 * contents. */
void ensure_project_state_directory(const std::filesystem::path& root);

/** @return True when the directory holds a project.voxel file. */
[[nodiscard]] bool is_project(const std::filesystem::path& root);
/** @brief Reads project.voxel, using defaults for missing or invalid keys. */
[[nodiscard]] ProjectSettings load_project(const std::filesystem::path& root);
/** @return True when project.voxel was written. */
bool save_project(const std::filesystem::path& root,
                  const ProjectSettings& settings);

/** @brief Creates a new project in the directory from the project template. */
[[nodiscard]] ProjectResult create_project(const std::filesystem::path& root);
/** @return The absolute game executable path, empty when none is configured. */
[[nodiscard]] std::filesystem::path
project_binary(const std::filesystem::path& root,
               const ProjectSettings& settings);
/** @return The exported schema path beside the game executable, empty when none
 * is configured. */
[[nodiscard]] std::filesystem::path
project_schema_path(const std::filesystem::path& root,
                    const ProjectSettings& settings);
/**
 * @brief Runs every build step in order, stopping at the first failure.
 * @param output Receives the output of each step.
 */
[[nodiscard]] ProjectResult build_project(const std::filesystem::path& root,
                                          const ProjectOutput& output);

/** @brief Parameters for generating a game behaviour source file. */
struct BehaviorRequest {
    std::string name;
    std::string type_key;
    std::filesystem::path directory{"src"};
    std::vector<std::string> recipes;
};

/** @brief A named template that adds a feature to a generated behaviour. */
struct BehaviorRecipe {
    std::string key;
    std::string summary;
};

/** @return The available behaviour recipes. */
[[nodiscard]] std::vector<BehaviorRecipe> behavior_recipes();

/** @brief The outcome of adding a behaviour to a project. */
struct BehaviorScaffold {
    bool ok{false};
    std::string message;
    std::filesystem::path source;
};

/** @return The PascalCase class name for a behaviour name. */
[[nodiscard]] std::string behavior_class_name(std::string_view name);
/** @return The snake_case file stem for a behaviour name. */
[[nodiscard]] std::string behavior_file_stem(std::string_view name);
/** @return The component type key, "game." plus the file stem. */
[[nodiscard]] std::string behavior_type_key(std::string_view name);
/** @return The generated source text, empty when the template cannot be read.
 */
[[nodiscard]] std::string behavior_source(const BehaviorRequest& request);
/** @brief Writes the behaviour source and lists it in the project's
 * CMakeLists.txt. */
[[nodiscard]] BehaviorScaffold
add_project_behavior(const std::filesystem::path& root,
                     const BehaviorRequest& request);

/** @brief One process in a project build with its progress and failure
 * messages. */
struct ProjectBuildStep {
    ProcessConfig process;
    std::string description;
    std::string failure_message;
};

/** @return The configure, compile and schema export steps for the project. */
[[nodiscard]] std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root,
                    const ProjectSettings& settings);
} // namespace voxel
