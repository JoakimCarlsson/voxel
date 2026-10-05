#include "ops/describe.hpp"
#include "ops/ops.hpp"
#include "ops/process.hpp"
#include "session/attach.hpp"

#include <array>
#include <exception>
#include <optional>
#include <string>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>
#include <voxel/game_schema.hpp>

namespace voxel::cli {
namespace {

/**
 * @brief Finds the editor executable beside the running one or in a sibling
 * build directory.
 * @return The path, or the bare executable name for a PATH lookup.
 */
[[nodiscard]] std::filesystem::path find_editor() {
    const std::filesystem::path directory = executable_path().parent_path();
    std::error_code problem;
#ifdef _WIN32
    const char* name = "voxel_editor.exe";
#else
    const char* name = "voxel_editor";
#endif
    if (!directory.empty()) {
        const std::array<std::filesystem::path, 3> candidates{
            directory / name, directory.parent_path() / "editor" / name,
            directory.parent_path() / "editor-release" / name};
        for (const std::filesystem::path& candidate : candidates) {
            if (std::filesystem::exists(candidate, problem)) {
                return candidate;
            }
        }
    }
    return std::filesystem::path{name};
}

/**
 * @brief Emits a chunk of child output as an event.
 * @param context The command context.
 * @param stage The event name.
 * @param chunk The output text.
 */
void stream(Context& context, const std::string& stage,
            std::string_view chunk) {
    Value event = Value::object();
    event.set("event", stage);
    event.set("message", std::string{chunk});
    context.emit(event);
}

/**
 * @brief Checks that the project's game executable exists.
 * @param binary The game executable path.
 * @return A failure result when it is not named or not built, or an empty
 * optional.
 */
[[nodiscard]] std::optional<OpResult>
unbuilt_game(const std::filesystem::path& binary) {
    if (binary.empty()) {
        return failed(ExitCode::Operation, "no_game_executable",
                      "This project names no game_executable");
    }
    std::error_code problem;
    if (!std::filesystem::exists(binary, problem)) {
        return failed(ExitCode::Operation, "not_built",
                      binary.generic_string() +
                          " does not exist; run voxel project build",
                      binary.generic_string(), {});
    }
    return std::nullopt;
}

/**
 * @brief Maps a child process exit code to a voxel exit code.
 * @param exit_code The child's exit code.
 */
[[nodiscard]] ExitCode code_for(int exit_code) {
    switch (exit_code) {
    case 0:
        return ExitCode::Success;
    case 130:
        return ExitCode::Interrupted;
    case 143:
        return ExitCode::Terminated;
    default:
        break;
    }
    return ExitCode::Operation;
}

} // namespace

OpResult project_build(Context& context, const Invocation&) {
    std::error_code problem;
    if (!std::filesystem::exists(context.root() / "CMakeLists.txt", problem)) {
        return failed(ExitCode::Operation, "no_cmake_project",
                      "This project has no CMakeLists.txt to build");
    }
    const std::vector<ProjectBuildStep> steps =
        project_build_steps(context.root(), context.settings());
    if (context.options().dry_run) {
        Value listed = Value::array();
        for (const ProjectBuildStep& step : steps) {
            listed.push(Value::text(step.description));
        }
        Value out = Value::object();
        out.set("steps", std::move(listed));
        return dry_run(std::move(out), "Build");
    }
    OpResult result;
    for (const ProjectBuildStep& step : steps) {
        Value started = Value::object();
        started.set("event", "step");
        started.set("message", step.description);
        context.emit(started);
        result.events.push_back(started);
        const CommandOutput ran =
            run_process(step.process, [&](std::string_view chunk) {
                stream(context, "output", chunk);
            });
        if (!ran.ok()) {
            return failed(ExitCode::Operation, "build_failed",
                          step.failure_message + (ran.started
                                                      ? std::string{}
                                                      : ": " + ran.output));
        }
    }
    Value out = Value::object();
    out.set("root", context.root().generic_string());
    out.set("steps", static_cast<std::int64_t>(steps.size()));
    out.set("command", "Build");
    result.shape = Shape::Fields;
    result.value = std::move(out);
    return result;
}

OpResult schema_export(Context& context, const Invocation&) {
    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    const std::filesystem::path schema =
        project_schema_path(context.root(), context.settings());
    if (binary.empty() || schema.empty()) {
        return failed(ExitCode::Operation, "no_game_executable",
                      "This project names no game_executable");
    }
    std::error_code problem;
    if (!std::filesystem::exists(binary, problem)) {
        return failed(ExitCode::Operation, "not_built",
                      binary.generic_string() +
                          " does not exist; run voxel project build",
                      binary.generic_string(), {});
    }
    Value out = Value::object();
    out.set("executable", binary.generic_string());
    out.set("schema", schema.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Export Schema");
    }
    ProcessConfig config;
    config.executable = binary;
    config.arguments = {"--voxel-export-schema", schema.generic_string()};
    config.working_directory = context.root();
    const CommandOutput ran = run_process(config, [&](std::string_view chunk) {
        stream(context, "output", chunk);
    });
    if (!ran.ok()) {
        return failed(ExitCode::Operation, "export_failed",
                      ran.output.empty() ? "Exporting the game schema failed"
                                         : ran.output);
    }
    try {
        const GameSchema exported = load_game_schema(schema);
        out.set("build", exported.build_id);
        out.set("types", static_cast<std::int64_t>(exported.types.size()));
    } catch (const std::exception& reason) {
        return failed(ExitCode::Document, "schema_unreadable", reason.what(),
                      schema.generic_string(), {});
    }
    out.set("command", "Export Schema");
    return fields(std::move(out));
}

OpResult schema_show(Context& context, const Invocation&) {
    if (!context.schema().has_value()) {
        return failed(ExitCode::Operation, "no_schema",
                      context.schema_message());
    }
    Value out = Value::array();
    for (const ComponentTypeDescriptor& type : context.schema()->types) {
        out.push(describe_component_type(type));
    }
    return rows(std::move(out));
}

OpResult schema_diff(Context& context, const Invocation&) {
    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    const std::string identity = executable_identity(binary);
    Value out = Value::object();
    out.set("executable", binary.generic_string());
    out.set("executable_build", identity);
    out.set("schema_build", context.schema().has_value()
                                ? context.schema()->build_id
                                : std::string{});
    out.set("fingerprint", context.schema().has_value()
                               ? context.schema()->fingerprint
                               : std::string{});
    out.set("stale", context.schema_stale());
    out.set("message", context.schema_message());
    OpResult result = fields(std::move(out));
    if (context.schema_stale() || !context.schema().has_value()) {
        result.failure = Failure{ExitCode::Document,
                                 "schema_stale",
                                 context.schema_message(),
                                 {},
                                 {}};
    }
    return result;
}

OpResult open_editor(Context& context, const Invocation&) {
    const std::vector<SessionEntry> sessions = find_sessions(context.root());
    Value out = Value::object();
    out.set("project", context.root().generic_string());
    if (!sessions.empty()) {
        out.set("session", sessions.front().name);
        out.set("endpoint", sessions.front().endpoint);
        Value request = Value::object();
        request.set("request", "focus");
        const Reply reply = ask_session(sessions.front(), request);
        out.set("focused", reply.ok);
        if (!reply.ok) {
            out.set("message", reply.error);
        }
        return fields(std::move(out));
    }
    const std::filesystem::path editor = find_editor();
    out.set("editor", editor.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Open");
    }
    ProcessConfig config;
    config.executable = editor;
    config.arguments = {context.root().generic_string()};
    config.working_directory = context.root();
    Process process{config};
    if (!process.started()) {
        return failed(ExitCode::Operation, "launch_failed",
                      "Could not start " + editor.generic_string() + ": " +
                          process.error());
    }
    out.set("pid", static_cast<std::int64_t>(process.id()));
    out.set("command", "Open");
    return fields(std::move(out));
}

[[nodiscard]] OpResult game_process(Context& context,
                                    const ProcessConfig& config, Value out,
                                    const char* label) {
    if (context.options().dry_run) {
        return dry_run(std::move(out), label);
    }
    const CommandOutput ran = run_process(config, [&](std::string_view chunk) {
        stream(context, "output", chunk);
    });
    if (!ran.started) {
        return failed(ExitCode::Operation, "launch_failed", ran.output);
    }
    out.set("exit_code", static_cast<std::int64_t>(ran.exit_code));
    OpResult result = fields(std::move(out));
    if (ran.exit_code != 0) {
        result.failure =
            Failure{code_for(ran.exit_code),
                    "game_failed",
                    "The game exited with " + std::to_string(ran.exit_code),
                    {},
                    {}};
    }
    return result;
}

OpResult render_game(Context& context, const Invocation& call) {
    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    if (std::optional<OpResult> missing = unbuilt_game(binary)) {
        return std::move(*missing);
    }
    const std::filesystem::path output =
        context.absolute(std::string{call.argument(0)});
    const std::string scene = call.option_or(
        "scene", context.settings().startup_scene.generic_string());
    ProcessConfig config;
    config.executable = binary;
    config.arguments.emplace_back("--headless");
    if (!scene.empty()) {
        config.arguments.emplace_back("--scene");
        config.arguments.push_back(scene);
    }
    config.arguments.emplace_back("--screenshot");
    config.arguments.push_back(output.generic_string());
    config.arguments.emplace_back("--after");
    config.arguments.push_back(call.option_or("after", "1"));
    config.arguments.emplace_back("--width");
    config.arguments.push_back(call.option_or("width", "1280"));
    config.arguments.emplace_back("--height");
    config.arguments.push_back(call.option_or("height", "720"));
    config.working_directory = context.asset_root();

    Value out = Value::object();
    out.set("executable", binary.generic_string());
    out.set("scene", scene);
    out.set("output", output.generic_string());
    return game_process(context, config, std::move(out), "Render");
}

OpResult profile_capture(Context& context, const Invocation& call) {
    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    if (std::optional<OpResult> missing = unbuilt_game(binary)) {
        return std::move(*missing);
    }
    const std::filesystem::path output =
        std::filesystem::absolute(context.working_directory() /
                                  std::string{call.argument(0)})
            .lexically_normal();
    const std::string scene = call.option_or(
        "scene", context.settings().startup_scene.generic_string());
    const std::uint64_t warmup = std::stoull(call.option_or("warmup", "60"));
    const std::uint64_t frames = std::stoull(call.option_or("frames", "600"));
    ProcessConfig config;
    config.executable = binary;
    if (!call.flag("window")) {
        config.arguments.emplace_back("--headless");
    }
    if (!scene.empty()) {
        config.arguments.emplace_back("--scene");
        config.arguments.push_back(scene);
    }
    config.arguments.emplace_back("--frames");
    config.arguments.push_back(std::to_string(warmup + frames));
    config.arguments.emplace_back("--profile");
    config.arguments.push_back(output.generic_string());
    config.arguments.emplace_back("--profile-warmup");
    config.arguments.push_back(std::to_string(warmup));
    config.arguments.emplace_back("--width");
    config.arguments.push_back(call.option_or("width", "1280"));
    config.arguments.emplace_back("--height");
    config.arguments.push_back(call.option_or("height", "720"));
    config.working_directory = context.asset_root();

    Value out = Value::object();
    out.set("executable", binary.generic_string());
    out.set("scene", scene);
    out.set("output", output.generic_string());
    out.set("warmup", static_cast<std::int64_t>(warmup));
    out.set("frames", static_cast<std::int64_t>(frames));
    return game_process(context, config, std::move(out), "Profile");
}

OpResult run_game(Context& context, const Invocation& call) {
    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    if (std::optional<OpResult> missing = unbuilt_game(binary)) {
        return std::move(*missing);
    }
    const std::string scene = call.option_or(
        "scene", context.settings().startup_scene.generic_string());
    ProcessConfig config;
    config.executable = binary;
    if (!scene.empty()) {
        config.arguments.emplace_back("--scene");
        config.arguments.push_back(scene);
    }
    const std::string screenshot = call.option_or("screenshot", {});
    if (!screenshot.empty()) {
        config.arguments.emplace_back("--screenshot");
        config.arguments.push_back(
            context.absolute(screenshot).generic_string());
        config.arguments.emplace_back("--after");
        config.arguments.push_back(call.option_or("after", "60"));
    }
    const std::string frames = call.option_or("frames", {});
    if (!frames.empty()) {
        config.arguments.emplace_back("--frames");
        config.arguments.push_back(frames);
    }
    config.working_directory = context.asset_root();
    Value out = Value::object();
    out.set("executable", binary.generic_string());
    out.set("scene", scene);
    if (!screenshot.empty()) {
        out.set("screenshot", context.absolute(screenshot).generic_string());
    }
    return game_process(context, config, std::move(out), "Run");
}

OpResult run_tests(Context& context, const Invocation& call) {
    const std::filesystem::path build = context.root() / "build";
    std::error_code problem;
    if (!std::filesystem::exists(build, problem)) {
        return failed(ExitCode::Operation, "not_built",
                      "There is no build directory; run voxel project build");
    }
    ProcessConfig config;
    config.executable = "ctest";
    config.arguments = {"--test-dir", build.generic_string(),
                        "--output-on-failure"};
    const std::string filter = call.option_or("filter", {});
    if (!filter.empty()) {
        config.arguments.emplace_back("-R");
        config.arguments.push_back(filter);
    }
    const std::string category = call.option_or("category", {});
    if (!category.empty()) {
        config.arguments.emplace_back("-L");
        config.arguments.push_back(category);
    }
    const std::string suite = call.option_or("suite", {});
    if (!suite.empty()) {
        config.arguments.emplace_back("-R");
        config.arguments.push_back("^" + suite);
    }
    config.working_directory = context.root();
    Value out = Value::object();
    out.set("build", build.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Test");
    }
    const CommandOutput ran = run_process(config, [&](std::string_view chunk) {
        stream(context, "output", chunk);
    });
    if (!ran.started) {
        return failed(ExitCode::Operation, "launch_failed",
                      ran.output.empty() ? "Could not start ctest"
                                         : ran.output);
    }
    out.set("exit_code", static_cast<std::int64_t>(ran.exit_code));
    OpResult result = fields(std::move(out));
    if (ran.exit_code != 0) {
        result.failure = Failure{ExitCode::TestsFailed,
                                 "tests_failed",
                                 "The project's tests failed",
                                 {},
                                 {}};
    }
    return result;
}

} // namespace voxel::cli
