#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <system_error>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {

OpResult asset_move(Context& context, const Invocation& call) {
    const std::string from{call.argument(0)};
    const std::string to{call.argument(1)};
    const std::filesystem::path source = context.absolute(from);
    const std::filesystem::path target = context.absolute(to);
    std::error_code problem;
    if (!std::filesystem::exists(source, problem)) {
        return failed(ExitCode::Usage, "no_such_asset",
                      from + " does not exist", from, {});
    }
    if (std::filesystem::exists(target, problem)) {
        return failed(ExitCode::Usage, "already_exists", to + " already exists",
                      to, {});
    }
    Value out = Value::object();
    out.set("from", from);
    out.set("to", to);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Move Asset");
    }
    std::filesystem::create_directories(target.parent_path(), problem);
    ensure_project_state_directory(context.root());
    std::string error;
    const AssetMove move{source, target, context.state_directory()};
    if (!move_asset(move, error)) {
        return failed(ExitCode::Operation, "move_failed", error, from, {});
    }
    context.assets().index().scan();
    out.set("asset", to_string(context.assets().index().id_for(to)));
    out.set("command", "Move Asset");
    return fields(std::move(out));
}

OpResult asset_remove(Context& context, const Invocation& call) {
    const std::string relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (!std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "no_such_asset",
                      relative + " does not exist", relative, {});
    }
    Value out = Value::object();
    out.set("path", relative);
    out.set("meta", std::filesystem::exists(asset_meta_path(path), problem));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Remove Asset");
    }
    const ProjectResult removed = remove_project_entry(path);
    if (!removed.ok) {
        return failed(ExitCode::Operation, "remove_failed", removed.message,
                      relative, {});
    }
    context.assets().index().scan();
    out.set("command", "Remove Asset");
    return fields(std::move(out));
}

OpResult asset_folder(Context& context, const Invocation& call) {
    const std::string relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "already_exists",
                      relative + " already exists", relative, {});
    }
    Value out = Value::object();
    out.set("path", relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "New Folder");
    }
    const ProjectResult made = create_project_folder(path);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message,
                      relative, {});
    }
    out.set("command", "New Folder");
    return fields(std::move(out));
}

OpResult asset_reimport(Context& context, const Invocation& call) {
    const std::string relative{call.argument(0)};
    Value out = Value::object();
    if (relative.empty()) {
        ProjectTree tree;
        tree.set_root(context.asset_root());
        tree.rescan();
        Value added = Value::array();
        for (const ProjectEntry& entry : tree.files()) {
            if (is_asset_path(entry.absolute) &&
                !load_asset_meta(entry.absolute).has_value()) {
                added.push(Value::text(entry.relative));
            }
        }
        out.set("imported", added);
        if (context.options().dry_run) {
            return dry_run(std::move(out), "Reimport");
        }
        for (const Value& entry : added.items()) {
            static_cast<void>(
                ensure_asset_meta(context.absolute(entry.as_text())));
        }
        context.assets().clear();
        context.assets().rescan();
        context.assets().index().scan();
        out.set("assets", static_cast<std::int64_t>(
                              context.assets().index().entries().size()));
        out.set("command", "Reimport");
        return fields(std::move(out));
    }
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (!std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "no_such_asset",
                      relative + " does not exist", relative, {});
    }
    out.set("path", relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Reimport");
    }
    context.assets().forget(relative);
    const AssetMeta meta = ensure_asset_meta(path);
    context.assets().index().scan();
    out.set("asset", to_string(meta.id));
    out.set("command", "Reimport");
    return fields(std::move(out));
}

} // namespace voxel::cli
