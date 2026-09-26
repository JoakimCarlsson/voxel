#pragma once

#include "command/table.hpp"
#include "command/workspace.hpp"

namespace voxel::cli {

[[nodiscard]] OpResult project_info(Context& context, const Invocation& call);
[[nodiscard]] OpResult project_init(Context& context, const Invocation& call);

[[nodiscard]] OpResult scene_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult ui_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_tree(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_validate(Context& context, const Invocation& call);
[[nodiscard]] OpResult scene_settings(Context& context, const Invocation& call);

[[nodiscard]] OpResult prefab_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult prefab_apply(Context& context, const Invocation& call);
[[nodiscard]] OpResult prefab_unpack(Context& context, const Invocation& call);

[[nodiscard]] OpResult entity_create(Context& context, const Invocation& call);
[[nodiscard]] OpResult entity_delete(Context& context, const Invocation& call);
[[nodiscard]] OpResult entity_rename(Context& context, const Invocation& call);
[[nodiscard]] OpResult entity_reparent(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult entity_reorder(Context& context, const Invocation& call);
[[nodiscard]] OpResult entity_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult entity_transform(Context& context,
                                        const Invocation& call);

[[nodiscard]] OpResult component_types(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult component_list(Context& context, const Invocation& call);
[[nodiscard]] OpResult component_add(Context& context, const Invocation& call);
[[nodiscard]] OpResult component_remove(Context& context,
                                        const Invocation& call);
[[nodiscard]] OpResult component_set(Context& context, const Invocation& call);
[[nodiscard]] OpResult component_reset(Context& context,
                                       const Invocation& call);

[[nodiscard]] OpResult instance_override(Context& context,
                                         const Invocation& call);
[[nodiscard]] OpResult instance_revert(Context& context,
                                       const Invocation& call);

[[nodiscard]] OpResult asset_list(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_find(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_reimport(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_move(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_remove(Context& context, const Invocation& call);
[[nodiscard]] OpResult asset_folder(Context& context, const Invocation& call);

[[nodiscard]] OpResult animation_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult animation_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult animation_set(Context& context, const Invocation& call);
[[nodiscard]] OpResult animation_track_add(Context& context,
                                           const Invocation& call);
[[nodiscard]] OpResult animation_track_remove(Context& context,
                                              const Invocation& call);
[[nodiscard]] OpResult animation_key_set(Context& context,
                                         const Invocation& call);
[[nodiscard]] OpResult animation_marker_set(Context& context,
                                            const Invocation& call);
[[nodiscard]] OpResult animation_marker_remove(Context& context,
                                               const Invocation& call);
[[nodiscard]] OpResult animation_key_remove(Context& context,
                                            const Invocation& call);

[[nodiscard]] OpResult particles_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult particles_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult particles_set(Context& context, const Invocation& call);

[[nodiscard]] OpResult apply_batch(Context& context, const Invocation& call);
[[nodiscard]] OpResult behavior_new(Context& context, const Invocation& call);
[[nodiscard]] OpResult behavior_recipe_list(Context& context,
                                            const Invocation& call);

[[nodiscard]] OpResult validate_project(Context& context,
                                        const Invocation& call);

[[nodiscard]] OpResult diff_documents(Context& context, const Invocation& call);
[[nodiscard]] OpResult project_status(Context& context, const Invocation& call);
[[nodiscard]] OpResult merge_conflicts(Context& context,
                                       const Invocation& call);

[[nodiscard]] OpResult project_build(Context& context, const Invocation& call);
[[nodiscard]] OpResult schema_export(Context& context, const Invocation& call);
[[nodiscard]] OpResult schema_show(Context& context, const Invocation& call);
[[nodiscard]] OpResult schema_diff(Context& context, const Invocation& call);
[[nodiscard]] OpResult open_editor(Context& context, const Invocation& call);
[[nodiscard]] OpResult run_game(Context& context, const Invocation& call);
[[nodiscard]] OpResult render_game(Context& context, const Invocation& call);
[[nodiscard]] OpResult run_tests(Context& context, const Invocation& call);

[[nodiscard]] OpResult profile_capture(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult profile_summary(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult profile_startup(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult profile_counters(Context& context,
                                        const Invocation& call);
[[nodiscard]] OpResult profile_compare(Context& context,
                                       const Invocation& call);
[[nodiscard]] OpResult profile_trace(Context& context, const Invocation& call);

[[nodiscard]] OpResult session_list(Context& context, const Invocation& call);
[[nodiscard]] OpResult session_attach(Context& context, const Invocation& call);
[[nodiscard]] OpResult session_status(Context& context, const Invocation& call);
[[nodiscard]] OpResult session_undo(Context& context, const Invocation& call);
[[nodiscard]] OpResult session_redo(Context& context, const Invocation& call);
[[nodiscard]] OpResult session_history(Context& context,
                                       const Invocation& call);

[[nodiscard]] OpResult show_help(Context& context, const Invocation& call);
[[nodiscard]] OpResult show_version(Context& context, const Invocation& call);
[[nodiscard]] OpResult show_environment(Context& context,
                                        const Invocation& call);
[[nodiscard]] OpResult run_doctor(Context& context, const Invocation& call);

} // namespace voxel::cli
