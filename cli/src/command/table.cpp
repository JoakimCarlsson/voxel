#include "command/table.hpp"

#include "ops/ops.hpp"

#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Describes a required positional argument.
 * @param name The argument name.
 * @param type The value type.
 * @param description The help text.
 */
[[nodiscard]] ArgumentSpec required(std::string name, ArgumentType type,
                                    std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), true,
                        false};
}

/**
 * @brief Describes an optional positional argument.
 * @param name The argument name.
 * @param type The value type.
 * @param description The help text.
 */
[[nodiscard]] ArgumentSpec optional_argument(std::string name,
                                             ArgumentType type,
                                             std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), false,
                        false};
}

/**
 * @brief Describes an optional argument that may repeat.
 * @param name The argument name.
 * @param type The value type.
 * @param description The help text.
 */
[[nodiscard]] ArgumentSpec many(std::string name, ArgumentType type,
                                std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), false,
                        true};
}

/**
 * @brief Describes an option that takes a value.
 * @param name The option name without dashes.
 * @param type The value type.
 * @param description The help text.
 */
[[nodiscard]] OptionSpec value_option(std::string name, ArgumentType type,
                                      std::string description) {
    OptionSpec option;
    option.name = std::move(name);
    option.type = type;
    option.description = std::move(description);
    return option;
}

/**
 * @brief Describes an option whose value is one of a fixed set.
 * @param name The option name without dashes.
 * @param description The help text.
 * @param accepted The accepted values.
 */
[[nodiscard]] OptionSpec choice_option(std::string name,
                                       std::string description,
                                       std::vector<std::string> accepted) {
    OptionSpec option = value_option(std::move(name), ArgumentType::Enum,
                                     std::move(description));
    option.options = std::move(accepted);
    return option;
}

/**
 * @brief Describes an option that takes no value.
 * @param name The option name without dashes.
 * @param description The help text.
 */
[[nodiscard]] OptionSpec flag_option(std::string name,
                                     std::string description) {
    OptionSpec option;
    option.name = std::move(name);
    option.type = ArgumentType::Boolean;
    option.description = std::move(description);
    option.flag = true;
    return option;
}

/** @brief Builds the table of every command. */
[[nodiscard]] std::vector<CommandSpec> build_table() {
    std::vector<CommandSpec> table;

    table.push_back(CommandSpec{
        .noun = "help",
        .summary = "The command table, its arguments and their types",
        .needs_project = false,
        .arguments = {many("command", ArgumentType::String,
                           "A command name, such as \"scene tree\"")},
        .run = show_help});

    table.push_back(CommandSpec{.noun = "version",
                                .summary = "The version of this build",
                                .needs_project = false,
                                .run = show_version});

    table.push_back(CommandSpec{.noun = "env",
                                .summary = "The environment this command reads",
                                .needs_project = false,
                                .run = show_environment});

    table.push_back(
        CommandSpec{.noun = "doctor",
                    .summary = "Check the project, the schema and the tools",
                    .needs_project = false,
                    .run = run_doctor});

    table.push_back(CommandSpec{
        .noun = "project",
        .verb = "init",
        .summary = "Create a project with its CMake project and startup scene",
        .mutating = true,
        .needs_project = false,
        .arguments = {optional_argument("directory", ArgumentType::Path,
                                        "Where to create it")},
        .run = project_init});

    table.push_back(CommandSpec{
        .noun = "project",
        .verb = "info",
        .summary =
            "Report settings, asset root, startup scene and game executable",
        .run = project_info});

    table.push_back(
        CommandSpec{.noun = "scene",
                    .verb = "new",
                    .summary = "Create an empty scene",
                    .mutating = true,
                    .arguments = {required("path", ArgumentType::Path,
                                           "Where to create it")},
                    .run = scene_new});

    table.push_back(
        CommandSpec{.noun = "ui",
                    .verb = "new",
                    .summary = "Create an empty interface document",
                    .mutating = true,
                    .arguments = {required("path", ArgumentType::Path,
                                           "Where to create it")},
                    .run = ui_new});

    table.push_back(CommandSpec{
        .noun = "scene",
        .verb = "tree",
        .summary = "Print a document's hierarchy",
        .arguments = {required(
            "document", ArgumentType::Address,
            "A scene, prefab or interface, optionally with a root entity")},
        .run = scene_tree});

    table.push_back(CommandSpec{
        .noun = "scene",
        .verb = "show",
        .summary = "Print one node, or the document when no node is named",
        .arguments = {required("address", ArgumentType::Address,
                               "A document or a node")},
        .run = scene_show});

    table.push_back(
        CommandSpec{.noun = "scene",
                    .verb = "validate",
                    .summary = "Report one document's diagnostics",
                    .arguments = {required("document", ArgumentType::Address,
                                           "A scene or prefab")},
                    .run = scene_validate});

    table.push_back(CommandSpec{
        .noun = "scene",
        .verb = "settings",
        .summary =
            "Read and write environment, physics, destruction and camera",
        .mutating = true,
        .arguments = {required("document", ArgumentType::Address, "A scene"),
                      many("assignment", ArgumentType::Assignment,
                           "<key>=<value>")},
        .run = scene_settings});

    table.push_back(CommandSpec{
        .noun = "prefab",
        .verb = "new",
        .summary = "Create a prefab, optionally from an existing subtree",
        .mutating = true,
        .arguments = {required("path", ArgumentType::Path,
                               "Where to create it")},
        .options = {value_option("from", ArgumentType::Address,
                                 "The node to extract")},
        .run = prefab_new});

    table.push_back(CommandSpec{
        .noun = "prefab",
        .verb = "apply",
        .summary = "Write an instance's overrides back into its prefab",
        .mutating = true,
        .arguments = {required("instance", ArgumentType::Address,
                               "A prefab instance")},
        .run = prefab_apply});

    table.push_back(CommandSpec{
        .noun = "prefab",
        .verb = "unpack",
        .summary = "Replace an instance with the entities it stands for",
        .mutating = true,
        .arguments = {required("instance", ArgumentType::Address,
                               "A prefab instance")},
        .run = prefab_unpack});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "create",
        .summary = "Create an entity, optionally with one component",
        .mutating = true,
        .arguments = {optional_argument("document", ArgumentType::Address,
                                        "The document to create it in")},
        .options = {value_option("parent", ArgumentType::Address,
                                 "The parent node"),
                    value_option("type", ArgumentType::String,
                                 "A component type to add"),
                    value_option("asset", ArgumentType::Path,
                                 "A model or prefab to place instead"),
                    value_option("name", ArgumentType::String,
                                 "The entity's name")},
        .run = entity_create});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "delete",
        .summary = "Delete a node and its subtree",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address, "A node")},
        .run = entity_delete});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "rename",
        .summary = "Rename a node",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address, "A node"),
                      required("name", ArgumentType::String, "The new name")},
        .run = entity_rename});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "reparent",
        .summary =
            "Move a node under another parent, keeping its place in the world",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address, "A node")},
        .options = {value_option("parent", ArgumentType::Address,
                                 "The new parent, empty for the root"),
                    value_option("index", ArgumentType::Integer,
                                 "Where among its siblings")},
        .run = entity_reparent});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "reorder",
        .summary = "Move a node among its siblings",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address, "A node"),
                      required("index", ArgumentType::Integer,
                               "The sibling index")},
        .run = entity_reorder});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "show",
        .summary = "Print one node",
        .arguments = {required("address", ArgumentType::Address, "A node")},
        .run = entity_show});

    table.push_back(CommandSpec{
        .noun = "entity",
        .verb = "transform",
        .summary = "Read and write a node's local transform",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address, "A node")},
        .options = {value_option("position", ArgumentType::String, "x,y,z"),
                    value_option("rotation", ArgumentType::String,
                                 "pitch,yaw,roll in degrees"),
                    value_option("scale", ArgumentType::String, "x,y,z")},
        .run = entity_transform});

    table.push_back(CommandSpec{
        .noun = "component",
        .verb = "types",
        .summary = "The component registry, including the project's own types",
        .options = {value_option("category", ArgumentType::String,
                                 "Only types in this category"),
                    choice_option("source", "Only engine or game types",
                                  {"engine", "game"})},
        .run = component_types});

    table.push_back(
        CommandSpec{.noun = "component",
                    .verb = "list",
                    .summary = "The components on one entity",
                    .arguments = {required("entity", ArgumentType::Address,
                                           "An entity address")},
                    .run = component_list});

    table.push_back(
        CommandSpec{.noun = "component",
                    .verb = "add",
                    .summary = "Add a component, pulling in its prerequisites",
                    .mutating = true,
                    .arguments = {required("entity", ArgumentType::Address,
                                           "An entity address"),
                                  required("type", ArgumentType::String,
                                           "A component type key")},
                    .run = component_add});

    table.push_back(CommandSpec{
        .noun = "component",
        .verb = "remove",
        .summary = "Remove a component",
        .mutating = true,
        .arguments = {required("entity", ArgumentType::Address,
                               "An entity address"),
                      required("type", ArgumentType::String,
                               "A component type key or component Guid")},
        .options = {flag_option("with-dependents",
                                "Also remove the components that need it")},
        .run = component_remove});

    table.push_back(
        CommandSpec{.noun = "component",
                    .verb = "set",
                    .summary = "Write component properties",
                    .mutating = true,
                    .arguments = {required("entity", ArgumentType::Address,
                                           "An entity address"),
                                  many("assignment", ArgumentType::Assignment,
                                       "<type>.<property>=<value>")},
                    .run = component_set});

    table.push_back(CommandSpec{
        .noun = "component",
        .verb = "reset",
        .summary = "Put a component's properties back to their defaults",
        .mutating = true,
        .arguments = {required("entity", ArgumentType::Address,
                               "An entity address"),
                      required("type", ArgumentType::String,
                               "A component type key or component Guid")},
        .run = component_reset});

    table.push_back(CommandSpec{
        .noun = "instance",
        .verb = "override",
        .summary = "Override a property inside a prefab instance",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address,
                               "<document>#<instance>@<entity>"),
                      required("assignment", ArgumentType::Assignment,
                               "<type>.<property>=<value>")},
        .run = instance_override});

    table.push_back(CommandSpec{
        .noun = "instance",
        .verb = "revert",
        .summary = "Drop one override, or every override on the instance",
        .mutating = true,
        .arguments = {required("address", ArgumentType::Address,
                               "<document>#<instance>@<entity>"),
                      optional_argument("property", ArgumentType::String,
                                        "<type>.<property>")},
        .run = instance_revert});

    table.push_back(
        CommandSpec{.noun = "asset",
                    .verb = "list",
                    .summary = "Every asset in the project",
                    .options = {value_option("kind", ArgumentType::String,
                                             "Only assets of this kind")},
                    .run = asset_list});

    table.push_back(
        CommandSpec{.noun = "asset",
                    .verb = "find",
                    .summary = "Assets whose path contains a needle",
                    .arguments = {required("needle", ArgumentType::String,
                                           "Part of a path")},
                    .options = {value_option("kind", ArgumentType::String,
                                             "Only assets of this kind")},
                    .run = asset_find});

    table.push_back(
        CommandSpec{.noun = "asset",
                    .verb = "show",
                    .summary = "One asset and its .meta identity",
                    .arguments = {required("asset", ArgumentType::String,
                                           "A path or an asset Guid")},
                    .run = asset_show});

    table.push_back(CommandSpec{
        .noun = "asset",
        .verb = "reimport",
        .summary = "Rescan an asset, or the whole library",
        .mutating = true,
        .arguments = {optional_argument("path", ArgumentType::Path,
                                        "One asset, or nothing for all")},
        .run = asset_reimport});

    table.push_back(CommandSpec{
        .noun = "asset",
        .verb = "move",
        .summary = "Move an asset with its .meta, journalling the move",
        .mutating = true,
        .arguments = {required("from", ArgumentType::Path, "The asset"),
                      required("to", ArgumentType::Path, "Its new path")},
        .run = asset_move});

    table.push_back(CommandSpec{
        .noun = "asset",
        .verb = "remove",
        .summary = "Delete an asset and its .meta",
        .mutating = true,
        .arguments = {required("path", ArgumentType::Path, "The asset")},
        .run = asset_remove});

    table.push_back(
        CommandSpec{.noun = "asset",
                    .verb = "folder",
                    .summary = "Create a folder in the project",
                    .mutating = true,
                    .arguments = {required("path", ArgumentType::Path,
                                           "Where to create it")},
                    .run = asset_folder});

    table.push_back(CommandSpec{
        .noun = "particles",
        .verb = "new",
        .summary = "Create a particle effect",
        .mutating = true,
        .arguments = {required("path", ArgumentType::Path,
                               "Where to create it, ending in .particles")},
        .run = particles_new});

    table.push_back(
        CommandSpec{.noun = "particles",
                    .verb = "show",
                    .summary = "A particle effect and its problems",
                    .arguments = {required("effect", ArgumentType::String,
                                           "A path or an asset Guid")},
                    .run = particles_show});

    table.push_back(CommandSpec{
        .noun = "particles",
        .verb = "set",
        .summary = "Write particle effect settings by key path",
        .mutating = true,
        .arguments = {required("effect", ArgumentType::String,
                               "A path or an asset Guid"),
                      many("assignment", ArgumentType::String,
                           "<key>=<value>, such as draw.sprite=smoke")},
        .run = particles_set});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "new",
        .summary = "Create an animation clip",
        .mutating = true,
        .arguments = {required("path", ArgumentType::Path,
                               "Where to create it")},
        .options = {value_option("name", ArgumentType::String,
                                 "The clip name the player addresses"),
                    value_option("duration", ArgumentType::Number,
                                 "Length in seconds"),
                    choice_option("loop", "How the clip repeats",
                                  {"none", "linear", "pingpong"})},
        .run = animation_new});

    table.push_back(
        CommandSpec{.noun = "anim",
                    .verb = "show",
                    .summary = "A clip, its tracks and their keys",
                    .arguments = {required("clip", ArgumentType::String,
                                           "A path or an asset Guid")},
                    .run = animation_show});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "set",
        .summary = "Change a clip name, duration, loop mode or step",
        .mutating = true,
        .arguments = {required("clip", ArgumentType::String,
                               "A path or an asset Guid")},
        .options = {value_option("name", ArgumentType::String,
                                 "The clip name the player addresses"),
                    value_option("duration", ArgumentType::Number,
                                 "Length in seconds"),
                    choice_option("loop", "How the clip repeats",
                                  {"none", "linear", "pingpong"}),
                    value_option("step", ArgumentType::Number,
                                 "The authoring snap in seconds")},
        .run = animation_set});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "track-add",
        .summary = "Add a track to a clip",
        .mutating = true,
        .arguments = {required("clip", ArgumentType::String,
                               "A path or an asset Guid"),
                      required("kind", ArgumentType::Enum,
                               "position, rotation, scale, active or event")},
        .options = {value_option("target", ArgumentType::String,
                                 "An entity path under the player"),
                    choice_option("interpolation", "How keys are read between",
                                  {"linear", "nearest", "cubic"})},
        .run = animation_track_add});

    table.push_back(
        CommandSpec{.noun = "anim",
                    .verb = "track-remove",
                    .summary = "Remove a track from a clip",
                    .mutating = true,
                    .arguments = {required("clip", ArgumentType::String,
                                           "A path or an asset Guid"),
                                  required("track", ArgumentType::Integer,
                                           "The track index")},
                    .run = animation_track_remove});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "key-set",
        .summary = "Write a key on a track",
        .mutating = true,
        .arguments =
            {required("clip", ArgumentType::String, "A path or an asset Guid"),
             required("track", ArgumentType::Integer, "The track index"),
             required("time", ArgumentType::Number, "Seconds into the clip")},
        .options = {value_option(
                        "value", ArgumentType::String,
                        "x,y,z for position and scale, x,y,z,degrees for "
                        "rotation, true or false for active, a name for event"),
                    choice_option("transition", "The curve out of this key",
                                  {"linear", "sine", "quad", "cubic", "expo",
                                   "circ", "back"}),
                    choice_option("ease", "Which end the curve eases",
                                  {"in", "out", "in_out", "out_in"})},
        .run = animation_key_set});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "key-remove",
        .summary = "Remove a key from a track",
        .mutating = true,
        .arguments =
            {required("clip", ArgumentType::String, "A path or an asset Guid"),
             required("track", ArgumentType::Integer, "The track index"),
             required("time", ArgumentType::Number, "Seconds into the clip")},
        .run = animation_key_remove});

    table.push_back(CommandSpec{
        .noun = "anim",
        .verb = "marker-set",
        .summary = "Name a time in a clip",
        .mutating = true,
        .arguments = {required("clip", ArgumentType::String,
                               "A path or an asset Guid"),
                      required("name", ArgumentType::String, "The marker name"),
                      required("time", ArgumentType::Number,
                               "Seconds into the clip")},
        .run = animation_marker_set});

    table.push_back(
        CommandSpec{.noun = "anim",
                    .verb = "marker-remove",
                    .summary = "Remove a named time from a clip",
                    .mutating = true,
                    .arguments = {required("clip", ArgumentType::String,
                                           "A path or an asset Guid"),
                                  required("name", ArgumentType::String,
                                           "The marker name")},
                    .run = animation_marker_remove});

    table.push_back(CommandSpec{
        .noun = "apply",
        .summary = "Apply a file of commands under one lock, as one undo entry",
        .mutating = true,
        .arguments = {required("file", ArgumentType::Path,
                               "A file of command lines")},
        .run = apply_batch});

    table.push_back(CommandSpec{
        .noun = "behavior",
        .verb = "new",
        .summary = "Scaffold a C++ behaviour and list it in CMakeLists.txt",
        .mutating = true,
        .arguments = {required("name", ArgumentType::String,
                               "The behaviour's name")},
        .options = {value_option("key", ArgumentType::String,
                                 "Its component type key"),
                    value_option("with", ArgumentType::String,
                                 "Recipes to scaffold, comma separated"),
                    value_option("directory", ArgumentType::Path,
                                 "Where to write the source")},
        .run = behavior_new});

    table.push_back(CommandSpec{
        .noun = "behavior",
        .verb = "recipes",
        .summary = "The engine capabilities a new behaviour can start from",
        .needs_project = false,
        .run = behavior_recipe_list});

    table.push_back(CommandSpec{
        .noun = "diff",
        .summary = "Compare two documents, or one against a revision",
        .arguments = {required("document", ArgumentType::Address,
                               "A scene or prefab"),
                      optional_argument("other", ArgumentType::Address,
                                        "A second document to compare with")},
        .options = {value_option("revision", ArgumentType::String,
                                 "The revision to compare against")},
        .run = diff_documents});

    table.push_back(CommandSpec{
        .noun = "status",
        .summary = "What the working tree changed, as document changes",
        .options = {value_option("revision", ArgumentType::String,
                                 "The revision to compare against")},
        .run = project_status});

    table.push_back(CommandSpec{
        .noun = "conflicts",
        .summary = "Documents a merge left unresolved, each side against base",
        .run = merge_conflicts});

    table.push_back(CommandSpec{
        .noun = "project",
        .verb = "build",
        .summary = "Run the project's build steps and stream their output",
        .mutating = true,
        .streams = true,
        .run = project_build,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "schema",
        .verb = "export",
        .summary = "Run the game executable to write its component schema",
        .mutating = true,
        .streams = true,
        .run = schema_export,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{.noun = "schema",
                                .verb = "show",
                                .summary = "The exported game schema",
                                .run = schema_show,
                                .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "schema",
        .verb = "diff",
        .summary = "Whether the schema matches the built executable",
        .run = schema_diff,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "open",
        .summary = "Launch the editor on this project, or find the one on it",
        .run = open_editor,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "run",
        .summary = "Launch the game as a separate process and stream it",
        .streams = true,
        .options = {value_option("scene", ArgumentType::Path,
                                 "The scene to start in"),
                    value_option("screenshot", ArgumentType::Path,
                                 "Write one rendered frame here and leave"),
                    value_option("after", ArgumentType::Integer,
                                 "Frames to run before the screenshot"),
                    value_option("frames", ArgumentType::Integer,
                                 "Frames to run before quitting")},
        .run = run_game,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "render",
        .summary = "Render one frame offscreen, without opening a window",
        .streams = true,
        .arguments = {required("output", ArgumentType::Path,
                               "Where to write the PNG")},
        .options =
            {value_option("scene", ArgumentType::Path, "The scene to render"),
             value_option("after", ArgumentType::Integer,
                          "Frames to simulate before the frame"),
             value_option("width", ArgumentType::Integer, "Pixels across"),
             value_option("height", ArgumentType::Integer, "Pixels down")},
        .run = render_game,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "profile",
        .verb = "capture",
        .summary = "Run the game and record a frame profile of every zone",
        .streams = true,
        .arguments = {required("output", ArgumentType::Path,
                               "Where to write the .vprof capture")},
        .options =
            {value_option("scene", ArgumentType::Path, "The scene to profile"),
             value_option("frames", ArgumentType::Integer,
                          "Frames to record, 600 by default"),
             value_option("warmup", ArgumentType::Integer,
                          "Frames to run before recording, 60 by default"),
             value_option("width", ArgumentType::Integer, "Pixels across"),
             value_option("height", ArgumentType::Integer, "Pixels down"),
             flag_option("window", "Run in a window instead of headless")},
        .run = profile_capture,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "profile",
        .verb = "summary",
        .summary = "Per-zone cost of a capture: mean, self and percentiles",
        .needs_project = false,
        .arguments = {required("capture", ArgumentType::Path,
                               "A .vprof capture")},
        .options = {value_option("skip", ArgumentType::Integer,
                                 "Frames to leave out at the start"),
                    choice_option("track", "Which zones to list",
                                  {"all", "cpu", "gpu", "worker"}),
                    choice_option(
                        "sort", "Tree order, or heaviest first by a figure",
                        {"tree", "mean", "self", "p95", "p99", "max"}),
                    value_option("top", ArgumentType::Integer,
                                 "List only this many zones")},
        .run = profile_summary,
        .schema = SchemaPolicy::Report});

    table.push_back(
        CommandSpec{.noun = "profile",
                    .verb = "startup",
                    .summary = "What startup, the first frame and warm-up cost",
                    .needs_project = false,
                    .arguments = {required("capture", ArgumentType::Path,
                                           "A .vprof capture")},
                    .run = profile_startup,
                    .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "profile",
        .verb = "counters",
        .summary = "The counters a capture recorded, with mean, min and max",
        .needs_project = false,
        .arguments = {required("capture", ArgumentType::Path,
                               "A .vprof capture")},
        .options = {value_option("skip", ArgumentType::Integer,
                                 "Frames to leave out at the start")},
        .run = profile_counters,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "profile",
        .verb = "compare",
        .summary = "What got slower or faster between two captures",
        .needs_project = false,
        .arguments = {required("base", ArgumentType::Path,
                               "The capture to compare against"),
                      required("other", ArgumentType::Path,
                               "The capture being judged")},
        .options = {value_option("skip", ArgumentType::Integer,
                                 "Frames to leave out at the start of each"),
                    value_option("threshold", ArgumentType::Number,
                                 "Percent change that counts, 5 by default"),
                    value_option("floor", ArgumentType::Number,
                                 "Milliseconds below which a change is "
                                 "noise, 0.05 by default"),
                    value_option("sigma", ArgumentType::Number,
                                 "Standard errors a change must exceed, 3 "
                                 "by default"),
                    flag_option("fail-on-regression",
                                "Exit nonzero when the frame got slower")},
        .run = profile_compare,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "profile",
        .verb = "trace",
        .summary = "Convert a capture to a Chrome trace for Perfetto",
        .needs_project = false,
        .arguments = {required("capture", ArgumentType::Path,
                               "A .vprof capture"),
                      required("output", ArgumentType::Path,
                               "Where to write the trace JSON")},
        .run = profile_trace,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "test",
        .summary = "Run the project's tests",
        .streams = true,
        .options = {value_option("filter", ArgumentType::String,
                                 "Only tests matching this expression"),
                    value_option("category", ArgumentType::String,
                                 "Only tests with this label"),
                    value_option("suite", ArgumentType::String,
                                 "Only tests in this suite")},
        .run = run_tests,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{.noun = "session",
                                .verb = "list",
                                .summary = "Editors open on this project",
                                .run = session_list,
                                .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{.noun = "session",
                                .verb = "attach",
                                .summary = "Talk to a running editor",
                                .run = session_attach,
                                .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{.noun = "session",
                                .verb = "status",
                                .summary = "Whether a session is reachable",
                                .run = session_status,
                                .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "undo",
        .summary = "Undo the last entry in the attached editor's history",
        .run = session_undo,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "redo",
        .summary = "Redo the last undone entry in the attached editor",
        .run = session_redo,
        .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{.noun = "history",
                                .summary = "The attached editor's undo history",
                                .run = session_history,
                                .schema = SchemaPolicy::Report});

    table.push_back(CommandSpec{
        .noun = "validate",
        .summary =
            "The whole project: identities, sidecars, references and overrides",
        .run = validate_project});

    return table;
}

/** @brief Builds the options accepted by every command. */
[[nodiscard]] std::vector<OptionSpec> build_global_options() {
    std::vector<OptionSpec> options;
    OptionSpec format =
        choice_option("format", "human on a terminal, tsv when piped",
                      {"human", "json", "ndjson", "tsv"});
    format.default_value = "human";
    options.push_back(std::move(format));
    options.push_back(flag_option(
        "dry-run", "Print the commands that would be applied, and apply none"));
    options.push_back(
        flag_option("attach", "Forward the command to a running editor"));
    options.push_back(value_option("session", ArgumentType::String,
                                   "The session to attach to"));
    options.push_back(flag_option("no-color", "Never colour the output"));
    options.push_back(flag_option("help", "Print this command's arguments"));
    return options;
}

} // namespace

std::string_view argument_type_key(ArgumentType type) noexcept {
    switch (type) {
    case ArgumentType::String:
        return "string";
    case ArgumentType::Path:
        return "path";
    case ArgumentType::Guid:
        return "guid";
    case ArgumentType::Address:
        return "address";
    case ArgumentType::Integer:
        return "integer";
    case ArgumentType::Number:
        return "number";
    case ArgumentType::Boolean:
        return "boolean";
    case ArgumentType::Enum:
        return "enum";
    case ArgumentType::Assignment:
        return "assignment";
    }
    return "string";
}

std::string_view Invocation::argument(std::size_t index) const noexcept {
    return index < arguments.size() ? std::string_view{arguments[index]}
                                    : std::string_view{};
}

std::size_t Invocation::count() const noexcept {
    return arguments.size();
}

const std::string* Invocation::option(std::string_view name) const noexcept {
    for (const auto& entry : named) {
        if (entry.first == name) {
            return &entry.second;
        }
    }
    return nullptr;
}

bool Invocation::flag(std::string_view name) const noexcept {
    const std::string* found = option(name);
    return found != nullptr && *found != "false";
}

std::string Invocation::option_or(std::string_view name,
                                  const std::string& fallback) const {
    const std::string* found = option(name);
    return found == nullptr ? fallback : *found;
}

std::string CommandSpec::name() const {
    return verb.empty() ? noun : noun + " " + verb;
}

std::span<const CommandSpec> command_table() {
    static const std::vector<CommandSpec> table = build_table();
    return table;
}

const CommandSpec* find_command(std::string_view noun, std::string_view verb) {
    for (const CommandSpec& entry : command_table()) {
        if (entry.noun == noun && entry.verb == verb) {
            return &entry;
        }
    }
    return nullptr;
}

std::vector<const CommandSpec*> commands_for(std::string_view noun) {
    std::vector<const CommandSpec*> found;
    for (const CommandSpec& entry : command_table()) {
        if (entry.noun == noun) {
            found.push_back(&entry);
        }
    }
    return found;
}

std::span<const OptionSpec> global_options() {
    static const std::vector<OptionSpec> options = build_global_options();
    return options;
}

} // namespace voxel::cli
