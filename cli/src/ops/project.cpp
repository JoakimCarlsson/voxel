#include "ops/ops.hpp"

#include <system_error>
#include <utility>

namespace voxel::cli {

OpResult project_info(Context& context, const Invocation&) {
    const ProjectSettings& settings = context.settings();
    Value out = Value::object();
    out.set("name", settings.name);
    out.set("root", context.root().generic_string());
    out.set("asset_root", context.asset_root().generic_string());
    out.set("startup_scene", settings.startup_scene.generic_string());
    out.set("game_executable", settings.game_executable.generic_string());
    out.set("game_arguments", settings.game_arguments);
    const std::filesystem::path binary =
        project_binary(context.root(), settings);
    std::error_code failure;
    out.set("game_built",
            !binary.empty() && std::filesystem::exists(binary, failure));
    out.set("schema", context.schema_message());
    out.set("schema_stale", context.schema_stale());
    out.set("component_types",
            static_cast<std::int64_t>(context.registry().types().size()));
    return fields(std::move(out));
}

} // namespace voxel::cli
