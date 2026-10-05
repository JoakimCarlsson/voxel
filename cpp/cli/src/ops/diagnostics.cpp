#include "ops/ops.hpp"
#include "ops/process.hpp"
#include "session/attach.hpp"

#include <system_error>
#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Appends one health check row.
 * @param out The array of rows.
 * @param name The check name.
 * @param ok Whether the check passed.
 * @param detail The explanation.
 */
void check(Value& out, std::string name, bool ok, std::string detail) {
    Value row = Value::object();
    row.set("check", std::move(name));
    row.set("state", ok ? "ok" : "problem");
    row.set("detail", std::move(detail));
    out.push(std::move(row));
}

} // namespace

OpResult run_doctor(Context& context, const Invocation&) {
    Value out = Value::array();
    const std::optional<Failure> opened = context.open(SchemaPolicy::Report);
    if (opened.has_value()) {
        check(out, "project", false, opened->message);
        return rows(std::move(out));
    }
    check(out, "project", true, context.root().generic_string());

    std::error_code problem;
    const std::filesystem::path assets = context.asset_root();
    check(out, "asset root", std::filesystem::is_directory(assets, problem),
          assets.generic_string());

    const std::filesystem::path binary =
        project_binary(context.root(), context.settings());
    check(out, "game executable",
          !binary.empty() && std::filesystem::exists(binary, problem),
          binary.empty() ? "The project names no game_executable"
                         : binary.generic_string());

    check(out, "game schema",
          context.schema().has_value() && !context.schema_stale(),
          context.schema_message());

    const std::size_t duplicates = context.assets().index().duplicates().size();
    check(out, "asset identities", duplicates == 0,
          duplicates == 0
              ? "No duplicate identities"
              : std::to_string(duplicates) + " assets share an identity");

    for (const char* tool : {"cmake", "ninja", "ctest", "git"}) {
        ProcessConfig config;
        config.executable = tool;
        config.arguments = {"--version"};
        config.working_directory = context.root();
        const CommandOutput ran = run_process(config);
        check(out, tool, ran.ok(),
              ran.ok() ? "on the PATH" : "not on the PATH");
    }

    const std::vector<SessionEntry> sessions = find_sessions(context.root());
    check(out, "editor session", true,
          sessions.empty()
              ? "no editor is open on this project"
              : sessions.front().name + " at " + sessions.front().endpoint);

    const std::filesystem::path startup =
        context.settings().startup_scene.empty()
            ? std::filesystem::path{}
            : context.absolute(context.settings().startup_scene);
    check(out, "startup scene",
          !startup.empty() && std::filesystem::exists(startup, problem),
          startup.empty() ? "The project names no startup_scene"
                          : startup.generic_string());

    OpResult result = rows(std::move(out));
    for (const Value& row : result.value.items()) {
        const Value* state = row.find("state");
        if (state != nullptr && state->as_text() == "problem") {
            result.failure = Failure{ExitCode::General,
                                     "doctor_problem",
                                     "This project has problems",
                                     {},
                                     {}};
            break;
        }
    }
    return result;
}

} // namespace voxel::cli
