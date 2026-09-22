#pragma once

#include <filesystem>
#include <functional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/process.hpp>

namespace voxel {

struct ProjectSettings {
    std::string name{"Untitled Project"};
    std::filesystem::path game_executable;
    std::string game_arguments;
    std::filesystem::path asset_root{"."};
    std::filesystem::path startup_scene;
    int viewport_width{1280};
    int viewport_height{720};
};

struct ProjectResult {
    bool ok{false};
    std::string message;
};

using ProjectOutput = std::function<void(std::string_view)>;

[[nodiscard]] std::filesystem::path
project_settings_path(const std::filesystem::path& root);
[[nodiscard]] std::filesystem::path
project_state_directory(const std::filesystem::path& root);
[[nodiscard]] std::filesystem::path
project_state_path(const std::filesystem::path& root);
void ensure_project_state_directory(const std::filesystem::path& root);

[[nodiscard]] bool is_project(const std::filesystem::path& root);
[[nodiscard]] ProjectSettings load_project(const std::filesystem::path& root);
bool save_project(const std::filesystem::path& root,
                  const ProjectSettings& settings);

[[nodiscard]] ProjectResult create_project(const std::filesystem::path& root);
[[nodiscard]] std::filesystem::path
project_binary(const std::filesystem::path& root,
               const ProjectSettings& settings);
[[nodiscard]] std::filesystem::path
project_schema_path(const std::filesystem::path& root,
                    const ProjectSettings& settings);
[[nodiscard]] ProjectResult build_project(const std::filesystem::path& root,
                                          const ProjectOutput& output);

struct BehaviorRequest {
    std::string name;
    std::string type_key;
    std::filesystem::path directory{"src"};
    std::vector<std::string> recipes;
};

struct BehaviorRecipe {
    std::string key;
    std::string summary;
};

[[nodiscard]] std::vector<BehaviorRecipe> behavior_recipes();

struct BehaviorScaffold {
    bool ok{false};
    std::string message;
    std::filesystem::path source;
};

[[nodiscard]] std::string behavior_class_name(std::string_view name);
[[nodiscard]] std::string behavior_file_stem(std::string_view name);
[[nodiscard]] std::string behavior_type_key(std::string_view name);
[[nodiscard]] std::string behavior_source(const BehaviorRequest& request);
[[nodiscard]] BehaviorScaffold
add_project_behavior(const std::filesystem::path& root,
                     const BehaviorRequest& request);

struct ProjectBuildStep {
    ProcessConfig process;
    std::string description;
    std::string failure_message;
};

[[nodiscard]] std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root,
                    const ProjectSettings& settings);
} // namespace voxel
