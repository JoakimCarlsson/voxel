#include "command/table.hpp"

#include "ops/ops.hpp"

#include <algorithm>
#include <utility>

namespace voxel::cli {
namespace {

[[nodiscard]] ArgumentSpec required(std::string name, ArgumentType type,
                                    std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), true,
                        false};
}

[[nodiscard]] ArgumentSpec optional_argument(std::string name,
                                             ArgumentType type,
                                             std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), false,
                        false};
}

[[nodiscard]] ArgumentSpec many(std::string name, ArgumentType type,
                                std::string description) {
    return ArgumentSpec{std::move(name), type, std::move(description), false,
                        true};
}

[[nodiscard]] OptionSpec value_option(std::string name, ArgumentType type,
                                      std::string description,
                                      std::string fallback = {}) {
    OptionSpec option;
    option.name = std::move(name);
    option.type = type;
    option.description = std::move(description);
    option.default_value = std::move(fallback);
    return option;
}

[[nodiscard]] OptionSpec flag_option(std::string name,
                                     std::string description) {
    OptionSpec option;
    option.name = std::move(name);
    option.type = ArgumentType::Boolean;
    option.description = std::move(description);
    option.flag = true;
    return option;
}

[[nodiscard]] std::vector<CommandSpec> build_table() {
    std::vector<CommandSpec> table;

    table.push_back(
        CommandSpec{"help",
                    {},
                    "The command table, its arguments and their types",
                    false,
                    false,
                    false,
                    {many("command", ArgumentType::String,
                          "A command name, such as \"scene tree\"")},
                    {},
                    show_help});

    table.push_back(CommandSpec{"version",
                                {},
                                "The version of this build",
                                false,
                                false,
                                false,
                                {},
                                {},
                                show_version});

    table.push_back(CommandSpec{"env",
                                {},
                                "The environment this command reads",
                                false,
                                false,
                                false,
                                {},
                                {},
                                show_environment});

    table.push_back(CommandSpec{"doctor",
                                {},
                                "Check the project, the schema and the tools",
                                false,
                                false,
                                false,
                                {},
                                {},
                                run_doctor});

    table.push_back(CommandSpec{"project",
                                "info",
                                "Report settings, asset root, startup scene "
                                "and game executable",
                                false,
                                true,
                                false,
                                {},
                                {},
                                project_info});

    table.push_back(CommandSpec{
        "scene",
        "tree",
        "Print a document's hierarchy",
        false,
        true,
        false,
        {required("document", ArgumentType::Address,
                  "A scene or prefab, optionally with a root entity")},
        {},
        scene_tree});

    table.push_back(CommandSpec{
        "scene",
        "show",
        "Print one node, or the document when no node is named",
        false,
        true,
        false,
        {required("address", ArgumentType::Address, "A document or a node")},
        {},
        scene_show});

    table.push_back(CommandSpec{
        "scene",
        "validate",
        "Report one document's diagnostics",
        false,
        true,
        false,
        {required("document", ArgumentType::Address, "A scene or prefab")},
        {},
        scene_validate});

    table.push_back(
        CommandSpec{"component",
                    "types",
                    "The component registry, including the project's own types",
                    false,
                    true,
                    false,
                    {},
                    {value_option("category", ArgumentType::String,
                                  "Only types in this category"),
                     value_option("source", ArgumentType::Enum,
                                  "Only engine or game types")},
                    component_types});

    table.back().options[1].options = {"engine", "game"};

    table.push_back(CommandSpec{
        "component",
        "list",
        "The components on one entity",
        false,
        true,
        false,
        {required("entity", ArgumentType::Address, "An entity address")},
        {},
        component_list});

    table.push_back(CommandSpec{"asset",
                                "list",
                                "Every asset in the project",
                                false,
                                true,
                                false,
                                {},
                                {value_option("kind", ArgumentType::String,
                                              "Only assets of this kind")},
                                asset_list});

    table.push_back(CommandSpec{
        "asset",
        "find",
        "Assets whose path contains a needle",
        false,
        true,
        false,
        {required("needle", ArgumentType::String, "Part of a path")},
        {value_option("kind", ArgumentType::String,
                      "Only assets of this kind")},
        asset_find});

    table.push_back(CommandSpec{
        "asset",
        "show",
        "One asset and its .meta identity",
        false,
        true,
        false,
        {required("asset", ArgumentType::String, "A path or an asset Guid")},
        {},
        asset_show});

    table.push_back(CommandSpec{
        "validate",
        {},
        "The whole project: identities, sidecars, references and overrides",
        false,
        true,
        false,
        {},
        {},
        validate_project});

    return table;
}

[[nodiscard]] std::vector<OptionSpec> build_global_options() {
    std::vector<OptionSpec> options;
    OptionSpec format =
        value_option("format", ArgumentType::Enum,
                     "human on a terminal, tsv when piped", "human");
    format.options = {"human", "json", "ndjson", "tsv"};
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
