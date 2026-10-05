#include "assets/project_bridge.hpp"

#include <algorithm>
#include <chrono>
#include <string>
#include <string_view>
#include <system_error>
#include <thread>
#include <utility>
#include <vector>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

#ifndef VOXEL_ENGINE_SOURCE_DIR
#define VOXEL_ENGINE_SOURCE_DIR ""
#endif

namespace voxel {
namespace {

constexpr const char* state_directory_name = ".voxel-editor";

/**
 * @brief Returns the engine source directory compiled into this build.
 * @return The directory as text, empty when none was compiled in.
 */
[[nodiscard]] std::string engine_directory() {
    return std::filesystem::path{VOXEL_ENGINE_SOURCE_DIR}.generic_string();
}

/**
 * @brief Appends a behaviour request.
 * @param out Request being built.
 * @param request Request to append.
 */
void put_behavior_request(ByteWriter& out, const BehaviorRequest& request) {
    out.string(request.name);
    out.string(request.type_key);
    out.string(request.directory.generic_string());
    out.count(request.recipes.size());
    for (const std::string& recipe : request.recipes) {
        out.string(recipe);
    }
}

/**
 * @brief Asks the Rust crate for the class name, file stem and type key of a
 * behaviour name.
 * @param name Behaviour name.
 * @return The three strings in that order.
 */
[[nodiscard]] std::vector<std::string> behavior_names(std::string_view name) {
    ByteWriter request;
    request.string(name);
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::BehaviorNames, request);
    ByteReader reader{answer};
    std::vector<std::string> names;
    names.push_back(reader.string());
    names.push_back(reader.string());
    names.push_back(reader.string());
    return names;
}

/**
 * @brief Runs one build process, forwarding its output until it exits.
 * @param config Process to launch.
 * @param output Receiver for output chunks; may be empty.
 * @param failure_message Message returned on failure.
 * @return Success, or failure with the message (and the launch error when it
 * did not start) when the exit code is nonzero.
 */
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
    process.drain();
    const std::string tail = process.take_output();
    if (!tail.empty() && output) {
        output(tail);
    }
    if (process.exit_code().value_or(1) != 0) {
        return {false, std::string{failure_message}};
    }
    return {true, {}};
}
/**
 * @brief Resolves the game executable and its exported schema of a project.
 * @param root Project directory.
 * @param settings The project's settings.
 * @return The executable path then the schema path, each empty when none is
 * configured.
 */
[[nodiscard]] std::pair<std::filesystem::path, std::filesystem::path>
resolve_project_paths(const std::filesystem::path& root,
                      const ProjectSettings& settings) {
    ByteWriter request;
    request.string(path_text(root));
    put_project_settings(request, settings);
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::ProjectPaths, request);
    ByteReader reader{answer};
    std::filesystem::path binary = path_from_text(reader.string());
    std::filesystem::path schema = path_from_text(reader.string());
    return {std::move(binary), std::move(schema)};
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
    ByteWriter request;
    request.string(path_text(root));
    static_cast<void>(project_call(ProjectOp::EnsureState, request));
}

bool is_project(const std::filesystem::path& root) {
    std::error_code failure;
    return std::filesystem::exists(project_settings_path(root), failure);
}

ProjectSettings load_project(const std::filesystem::path& root) {
    ByteWriter request;
    request.string(path_text(root));
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::LoadProject, request);
    ByteReader reader{answer};
    return get_project_settings(reader);
}

bool save_project(const std::filesystem::path& root,
                  const ProjectSettings& settings) {
    ByteWriter request;
    request.string(path_text(root));
    put_project_settings(request, settings);
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::SaveProject, request);
    ByteReader reader{answer};
    return reader.boolean();
}

std::filesystem::path project_binary(const std::filesystem::path& root,
                                     const ProjectSettings& settings) {
    return resolve_project_paths(root, settings).first;
}

std::filesystem::path project_schema_path(const std::filesystem::path& root,
                                          const ProjectSettings& settings) {
    return resolve_project_paths(root, settings).second;
}

ProjectResult create_project(const std::filesystem::path& root) {
    ByteWriter request;
    request.string(path_text(root));
    request.string(engine_directory());
    return project_outcome(ProjectOp::CreateProject, request);
}

std::string behavior_class_name(std::string_view name) {
    return behavior_names(name)[0];
}

std::string behavior_file_stem(std::string_view name) {
    return behavior_names(name)[1];
}

std::string behavior_type_key(std::string_view name) {
    return behavior_names(name)[2];
}

std::vector<BehaviorRecipe> behavior_recipes() {
    ByteWriter request;
    request.string(engine_directory());
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::Recipes, request);
    ByteReader reader{answer};
    const std::size_t count = reader.count();
    std::vector<BehaviorRecipe> found;
    found.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        BehaviorRecipe recipe;
        recipe.key = reader.string();
        recipe.summary = reader.string();
        found.push_back(std::move(recipe));
    }
    return found;
}

std::string behavior_source(const BehaviorRequest& request) {
    ByteWriter bytes;
    bytes.string(engine_directory());
    put_behavior_request(bytes, request);
    return answer_text(project_call(ProjectOp::BehaviorSource, bytes));
}

BehaviorScaffold add_project_behavior(const std::filesystem::path& root,
                                      const BehaviorRequest& request) {
    ByteWriter bytes;
    bytes.string(path_text(root));
    bytes.string(engine_directory());
    put_behavior_request(bytes, request);
    BehaviorScaffold scaffold;
    try {
        const std::vector<std::uint8_t> answer =
            project_call(ProjectOp::AddBehavior, bytes);
        ByteReader reader{answer};
        scaffold.ok = reader.boolean();
        scaffold.message = reader.string();
        scaffold.source = path_from_text(reader.string());
    } catch (const std::exception& problem) {
        scaffold.message = problem.what();
    }
    return scaffold;
}

std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root,
                    const ProjectSettings& settings) {
    ByteWriter request;
    request.string(path_text(root));
    put_project_settings(request, settings);
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::BuildSteps, request);
    ByteReader reader{answer};
    const std::size_t count = reader.count();
    std::vector<ProjectBuildStep> steps;
    steps.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        ProjectBuildStep step;
        step.process.executable = path_from_text(reader.string());
        const std::size_t arguments = reader.count();
        for (std::size_t argument = 0; argument < arguments; ++argument) {
            step.process.arguments.push_back(reader.string());
        }
        step.process.working_directory = path_from_text(reader.string());
        step.description = reader.string();
        step.failure_message = reader.string();
        steps.push_back(std::move(step));
    }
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
