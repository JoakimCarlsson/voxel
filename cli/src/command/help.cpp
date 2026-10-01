#include "command/table.hpp"
#include "ops/ops.hpp"

#include <utility>

#ifndef VOXEL_CLI_VERSION
#define VOXEL_CLI_VERSION "0.0.0"
#endif

namespace voxel::cli {
namespace {

/** @brief Describes an argument as an object for the help listing. */
[[nodiscard]] Value describe_argument(const ArgumentSpec& argument) {
    Value out = Value::object();
    out.set("name", argument.name);
    out.set("type", std::string{argument_type_key(argument.type)});
    out.set("required", argument.required);
    out.set("variadic", argument.variadic);
    out.set("description", argument.description);
    return out;
}

/** @brief Describes an option as an object for the help listing. */
[[nodiscard]] Value describe_option(const OptionSpec& option) {
    Value out = Value::object();
    out.set("name", "--" + option.name);
    out.set("type", std::string{argument_type_key(option.type)});
    out.set("flag", option.flag);
    out.set("default", option.default_value);
    out.set("description", option.description);
    if (!option.options.empty()) {
        Value accepted = Value::array();
        for (const std::string& entry : option.options) {
            accepted.push(Value::text(entry));
        }
        out.set("accepts", std::move(accepted));
    }
    return out;
}

/**
 * @brief Describes a command with its arguments and options for the help
 * listing.
 */
[[nodiscard]] Value describe_command(const CommandSpec& command) {
    Value out = Value::object();
    out.set("command", command.name());
    out.set("summary", command.summary);
    out.set("mutating", command.mutating);
    Value arguments = Value::array();
    for (const ArgumentSpec& argument : command.arguments) {
        arguments.push(describe_argument(argument));
    }
    out.set("arguments", std::move(arguments));
    Value options = Value::array();
    for (const OptionSpec& option : command.options) {
        options.push(describe_option(option));
    }
    out.set("options", std::move(options));
    return out;
}

} // namespace

OpResult show_help(Context&, const Invocation& call) {
    if (call.count() == 0) {
        Value out = Value::array();
        for (const CommandSpec& command : command_table()) {
            out.push(describe_command(command));
        }
        Value globals = Value::array();
        for (const OptionSpec& option : global_options()) {
            globals.push(describe_option(option));
        }
        Value row = Value::object();
        row.set("command", "(global options)");
        row.set("summary", "Accepted by every command");
        row.set("mutating", false);
        row.set("arguments", Value::array());
        row.set("options", std::move(globals));
        out.push(std::move(row));
        return rows(std::move(out));
    }
    std::string noun{call.argument(0)};
    std::string verb{call.argument(1)};
    const CommandSpec* command = find_command(noun, verb);
    if (command == nullptr && verb.empty()) {
        const std::vector<const CommandSpec*> family = commands_for(noun);
        if (!family.empty()) {
            Value out = Value::array();
            for (const CommandSpec* entry : family) {
                out.push(describe_command(*entry));
            }
            return rows(std::move(out));
        }
    }
    if (command == nullptr) {
        return failed(ExitCode::Usage, "unknown_command",
                      "There is no command " + noun +
                          (verb.empty() ? std::string{} : " " + verb));
    }
    return fields(describe_command(*command));
}

OpResult show_version(Context&, const Invocation&) {
    Value out = Value::object();
    out.set("version", VOXEL_CLI_VERSION);
    out.set("commands", static_cast<std::int64_t>(command_table().size()));
    return fields(std::move(out));
}

OpResult show_environment(Context& context, const Invocation&) {
    const Environment environment = read_environment();
    Value out = Value::object();
    out.set("VOXEL_PROJECT", environment.project);
    out.set("VOXEL_FORMAT", environment.format);
    out.set("VOXEL_SESSION", environment.session);
    out.set("VOXEL_NO_COLOR", environment.no_color);
    out.set("working_directory", context.working_directory().generic_string());
    out.set("format", std::string{format_key(context.options().format)});
    return fields(std::move(out));
}

} // namespace voxel::cli
