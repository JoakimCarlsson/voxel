#pragma once

#include "command/table.hpp"

namespace voxel::cli {

[[nodiscard]] OpResult project_info(Context& context, const Invocation& call);

[[nodiscard]] OpResult scene_tree(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_validate(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_settings(Context& context, const Invocation& call);

[[nodiscard]] OpResult component_types(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult component_list(Context& context, const Invocation& call);

[[nodiscard]] OpResult asset_list(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_find(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_show(Context& context, const Invocation& call);

[[nodiscard]] OpResult validate_project(Context& context,
                                        const Invocation& call);

[[nodiscard]] OpResult show_help(Context& context, const Invocation& call);
[[nodiscard]] OpResult show_version(Context& context, const Invocation& call);
[[nodiscard]] OpResult show_environment(Context& context,
                                        const Invocation& call);
[[nodiscard]] OpResult run_doctor(Context& context, const Invocation& call);

} // namespace voxel::cli
