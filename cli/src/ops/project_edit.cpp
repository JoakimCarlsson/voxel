#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <algorithm>
#include <exception>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {

OpResult project_init(Context& context, const Invocation& call) {
    const std::string wanted{call.argument(0)};
    const std::filesystem::path root =
        wanted.empty()
            ? context.working_directory()
            : (context.working_directory() / wanted).lexically_normal();
    if (is_project(root)) {
        return failed(ExitCode::Usage, "already_a_project",
                      root.generic_string() + " already has a project.voxel",
                      root.generic_string(), {});
    }
    Value out = Value::object();
    out.set("root", root.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), "New Project");
    }
    const ProjectResult made = create_project(root);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message,
                      root.generic_string(), {});
    }
    const ProjectSettings settings = load_project(root);
    out.set("name", settings.name);
    out.set("startup_scene", settings.startup_scene.generic_string());
    out.set("game_executable", settings.game_executable.generic_string());
    out.set("command", "New Project");
    return fields(std::move(out));
}

namespace {

/**
 * @brief Creates a new document asset at the path in the first argument.
 * @param context The command context.
 * @param call The invocation.
 * @param kind The kind of document to create.
 * @param command The command's name reported in the result.
 * @return The path and asset identity, or a failure when the file exists or
 * cannot be created.
 */
[[nodiscard]] OpResult new_document(Context& context, const Invocation& call,
                                    DocumentAssetKind kind,
                                    const char* command) {
    const std::filesystem::path relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "already_exists",
                      relative.generic_string() + " already exists",
                      relative.generic_string(), {});
    }
    Value out = Value::object();
    out.set("path", relative.generic_string());
    if (context.options().dry_run) {
        return dry_run(std::move(out), command);
    }
    const ProjectResult made = create_document_asset(path, kind);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message,
                      relative.generic_string(), {});
    }
    context.assets().index().scan();
    out.set("asset", to_string(context.assets().index().id_for(
                         relative.generic_string())));
    out.set("command", command);
    return fields(std::move(out));
}

} // namespace

OpResult scene_new(Context& context, const Invocation& call) {
    return new_document(context, call, DocumentAssetKind::Scene, "New Scene");
}

OpResult ui_new(Context& context, const Invocation& call) {
    return new_document(context, call, DocumentAssetKind::Ui, "New Interface");
}

OpResult behavior_recipe_list(Context&, const Invocation&) {
    Value out = Value::array();
    for (const BehaviorRecipe& recipe : behavior_recipes()) {
        Value row = Value::object();
        row.set("recipe", recipe.key);
        row.set("summary", recipe.summary);
        out.push(std::move(row));
    }
    return rows(std::move(out));
}

OpResult behavior_new(Context& context, const Invocation& call) {
    BehaviorRequest request;
    request.name = std::string{call.argument(0)};
    request.type_key = call.option_or("key", {});
    const std::string wanted = call.option_or("with", {});
    std::size_t start = 0;
    while (start < wanted.size()) {
        std::size_t end = wanted.find(',', start);
        if (end == std::string::npos) {
            end = wanted.size();
        }
        std::string one = wanted.substr(start, end - start);
        start = end + 1;
        if (one.empty()) {
            continue;
        }
        const std::vector<BehaviorRecipe> known = behavior_recipes();
        const bool exists =
            std::ranges::any_of(known, [&](const BehaviorRecipe& recipe) {
                return recipe.key == one;
            });
        if (!exists) {
            std::string named;
            for (const BehaviorRecipe& recipe : known) {
                if (!named.empty()) {
                    named += ", ";
                }
                named += recipe.key;
            }
            std::string message{"No behaviour recipe is named "};
            message += one;
            message += "; voxel behavior recipes lists ";
            message += named;
            return failed(ExitCode::Usage, "unknown_recipe", message, {}, one);
        }
        request.recipes.push_back(std::move(one));
    }
    const std::string directory = call.option_or("directory", {});
    if (!directory.empty()) {
        request.directory = directory;
    }
    if (request.name.empty()) {
        return failed(ExitCode::Usage, "missing_argument",
                      "behavior new needs a name");
    }
    Value out = Value::object();
    out.set("name", request.name);
    out.set("type", request.type_key.empty() ? behavior_type_key(request.name)
                                             : request.type_key);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "New Behaviour");
    }
    const BehaviorScaffold made = add_project_behavior(context.root(), request);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message, {},
                      {});
    }
    out.set("source", made.source.generic_string());
    out.set("command", "New Behaviour");
    return fields(std::move(out));
}

} // namespace voxel::cli
