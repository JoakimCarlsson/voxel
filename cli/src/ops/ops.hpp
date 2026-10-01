#pragma once

#include "command/table.hpp"
#include "command/workspace.hpp"

namespace voxel::cli {

/**
 * @brief Runs the command: report settings, asset root, startup scene and game
 * executable.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult project_info(Context& context, const Invocation& call);
/**
 * @brief Runs the command: create a project with its CMake project and startup
 * scene.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult project_init(Context& context, const Invocation& call);

/**
 * @brief Runs the command: create an empty scene.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult scene_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: create an empty interface document.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult ui_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: print a document's hierarchy.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult scene_tree(Context& context, const Invocation& call);
/**
 * @brief Runs the command: print one node, or the document when no node is
 * named.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult scene_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: report one document's diagnostics.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult scene_validate(Context& context, const Invocation& call);
/**
 * @brief Runs the command: read and write environment, physics, destruction and
 * camera.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult scene_settings(Context& context, const Invocation& call);

/**
 * @brief Runs the command: create a prefab, optionally from an existing
 * subtree.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult prefab_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: write an instance's overrides back into its prefab.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult prefab_apply(Context& context, const Invocation& call);
/**
 * @brief Runs the command: replace an instance with the entities it stands for.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult prefab_unpack(Context& context, const Invocation& call);

/**
 * @brief Runs the command: create an entity, optionally with one component.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_create(Context& context, const Invocation& call);
/**
 * @brief Runs the command: delete a node and its subtree.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_delete(Context& context, const Invocation& call);
/**
 * @brief Runs the command: rename a node.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_rename(Context& context, const Invocation& call);
/**
 * @brief Runs the command: move a node under another parent, keeping its place
 * in the world.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_reparent(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: move a node among its siblings.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_reorder(Context& context, const Invocation& call);
/**
 * @brief Runs the command: print one node.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: read and write a node's local transform.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult entity_transform(Context& context,
                                        const Invocation& call);

/**
 * @brief Runs the command: the component registry, including the project's own
 * types.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_types(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: the components on one entity.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_list(Context& context, const Invocation& call);
/**
 * @brief Runs the command: add a component, pulling in its prerequisites.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_add(Context& context, const Invocation& call);
/**
 * @brief Runs the command: remove a component.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_remove(Context& context,
                                        const Invocation& call);
/**
 * @brief Runs the command: write component properties.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_set(Context& context, const Invocation& call);
/**
 * @brief Runs the command: put a component's properties back to their defaults.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult component_reset(Context& context,
                                       const Invocation& call);

/**
 * @brief Runs the command: override a property inside a prefab instance.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult instance_override(Context& context,
                                         const Invocation& call);
/**
 * @brief Runs the command: drop one override, or every override on the
 * instance.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult instance_revert(Context& context,
                                       const Invocation& call);

/**
 * @brief Runs the command: every asset in the project.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_list(Context& context, const Invocation& call);
/**
 * @brief Runs the command: assets whose path contains a needle.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_find(Context& context, const Invocation& call);
/**
 * @brief Runs the command: one asset and its .meta identity.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: rescan an asset, or the whole library.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_reimport(Context& context, const Invocation& call);
/**
 * @brief Runs the command: move an asset with its .meta, journalling the move.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_move(Context& context, const Invocation& call);
/**
 * @brief Runs the command: delete an asset and its .meta.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_remove(Context& context, const Invocation& call);
/**
 * @brief Runs the command: create a folder in the project.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult asset_folder(Context& context, const Invocation& call);

/**
 * @brief Runs the command: create an animation clip.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: a clip, its tracks and their keys.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: change a clip name, duration, loop mode or step.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_set(Context& context, const Invocation& call);
/**
 * @brief Runs the command: add a track to a clip.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_track_add(Context& context,
                                           const Invocation& call);
/**
 * @brief Runs the command: remove a track from a clip.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_track_remove(Context& context,
                                              const Invocation& call);
/**
 * @brief Runs the command: write a key on a track.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_key_set(Context& context,
                                         const Invocation& call);
/**
 * @brief Runs the command: name a time in a clip.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_marker_set(Context& context,
                                            const Invocation& call);
/**
 * @brief Runs the command: remove a named time from a clip.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_marker_remove(Context& context,
                                               const Invocation& call);
/**
 * @brief Runs the command: remove a key from a track.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult animation_key_remove(Context& context,
                                            const Invocation& call);

/**
 * @brief Runs the command: create a particle effect.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult particles_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: a particle effect and its problems.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult particles_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: write particle effect settings by key path.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult particles_set(Context& context, const Invocation& call);

/**
 * @brief Runs the command: apply a file of commands under one lock, as one undo
 * entry.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult apply_batch(Context& context, const Invocation& call);
/**
 * @brief Runs the command: scaffold a C++ behaviour and list it in
 * CMakeLists.txt.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult behavior_new(Context& context, const Invocation& call);
/**
 * @brief Runs the command: the engine capabilities a new behaviour can start
 * from.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult behavior_recipe_list(Context& context,
                                            const Invocation& call);

/**
 * @brief Runs the command: the whole project: identities, sidecars, references
 * and overrides.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult validate_project(Context& context,
                                        const Invocation& call);

/**
 * @brief Runs the command: compare two documents, or one against a revision.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult diff_documents(Context& context, const Invocation& call);
/**
 * @brief Runs the command: what the working tree changed, as document changes.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult project_status(Context& context, const Invocation& call);
/**
 * @brief Runs the command: documents a merge left unresolved, each side against
 * base.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult merge_conflicts(Context& context,
                                       const Invocation& call);

/**
 * @brief Runs the command: run the project's build steps and stream their
 * output.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult project_build(Context& context, const Invocation& call);
/**
 * @brief Runs the command: run the game executable to write its component
 * schema.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult schema_export(Context& context, const Invocation& call);
/**
 * @brief Runs the command: the exported game schema.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult schema_show(Context& context, const Invocation& call);
/**
 * @brief Runs the command: whether the schema matches the built executable.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult schema_diff(Context& context, const Invocation& call);
/**
 * @brief Runs the command: launch the editor on this project, or find the one
 * on it.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult open_editor(Context& context, const Invocation& call);
/**
 * @brief Runs the command: launch the game as a separate process and stream it.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult run_game(Context& context, const Invocation& call);
/**
 * @brief Runs the command: render one frame offscreen, without opening a
 * window.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult render_game(Context& context, const Invocation& call);
/**
 * @brief Runs the command: run the project's tests.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult run_tests(Context& context, const Invocation& call);

/**
 * @brief Runs the command: run the game and record a frame profile of every
 * zone.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_capture(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: per-zone cost of a capture: mean, self and
 * percentiles.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_summary(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: what startup, the first frame and warm-up cost.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_startup(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: the counters a capture recorded, with mean, min and
 * max.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_counters(Context& context,
                                        const Invocation& call);
/**
 * @brief Runs the command: what got slower or faster between two captures.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_compare(Context& context,
                                       const Invocation& call);
/**
 * @brief Runs the command: convert a capture to a Chrome trace for Perfetto.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult profile_trace(Context& context, const Invocation& call);

/**
 * @brief Runs the command: editors open on this project.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_list(Context& context, const Invocation& call);
/**
 * @brief Runs the command: talk to a running editor.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_attach(Context& context, const Invocation& call);
/**
 * @brief Runs the command: whether a session is reachable.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_status(Context& context, const Invocation& call);
/**
 * @brief Runs the command: undo the last entry in the attached editor's
 * history.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_undo(Context& context, const Invocation& call);
/**
 * @brief Runs the command: redo the last undone entry in the attached editor.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_redo(Context& context, const Invocation& call);
/**
 * @brief Runs the command: the attached editor's undo history.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult session_history(Context& context,
                                       const Invocation& call);

/**
 * @brief Runs the command: the command table, its arguments and their types.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult show_help(Context& context, const Invocation& call);
/**
 * @brief Runs the command: the version of this build.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult show_version(Context& context, const Invocation& call);
/**
 * @brief Runs the command: the environment this command reads.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult show_environment(Context& context,
                                        const Invocation& call);
/**
 * @brief Runs the command: check the project, the schema and the tools.
 * @param context The command context.
 * @param call The parsed arguments and options.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult run_doctor(Context& context, const Invocation& call);

} // namespace voxel::cli
