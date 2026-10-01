#include "command/dispatch.hpp"

#include "ops/lock.hpp"
#include "ops/ops.hpp"

#include <algorithm>
#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Finds an option by name among a command's options and the global
 * options.
 * @param command The command, or null to search only the global options.
 * @param name The option name without dashes.
 * @return The option, or null when unknown.
 */
[[nodiscard]] const OptionSpec* find_option(const CommandSpec* command,
                                            std::string_view name) {
    if (command != nullptr) {
        for (const OptionSpec& option : command->options) {
            if (option.name == name) {
                return &option;
            }
        }
    }
    for (const OptionSpec& option : global_options()) {
        if (option.name == name) {
            return &option;
        }
    }
    return nullptr;
}

/**
 * @brief Lists a noun's verbs separated by commas.
 * @param noun The command group.
 */
[[nodiscard]] std::string known_verbs(std::string_view noun) {
    std::string text;
    for (const CommandSpec* entry : commands_for(noun)) {
        if (entry->verb.empty()) {
            continue;
        }
        if (!text.empty()) {
            text += ", ";
        }
        text += entry->verb;
    }
    return text;
}

/**
 * @brief Splits tokens into positional arguments and validated options.
 * @param command The command being parsed.
 * @param tokens The tokens after the command name.
 * @param call Receives the arguments and options.
 * @return A usage failure for an unknown option, a missing value or a value
 * outside the accepted choices.
 */
[[nodiscard]] std::optional<Failure>
read_options(const CommandSpec& command, std::span<const std::string> tokens,
             Invocation& call) {
    for (std::size_t index = 0; index < tokens.size(); ++index) {
        const std::string& token = tokens[index];
        if (!token.starts_with("--")) {
            call.arguments.push_back(token);
            continue;
        }
        std::string name = token.substr(2);
        std::string value;
        bool inline_value = false;
        const std::size_t equals = name.find('=');
        if (equals != std::string::npos) {
            value = name.substr(equals + 1);
            name = name.substr(0, equals);
            inline_value = true;
        }
        const OptionSpec* option = find_option(&command, name);
        if (option == nullptr) {
            return Failure{ExitCode::Usage,
                           "unknown_option",
                           command.name() + " has no option --" + name,
                           {},
                           {}};
        }
        if (option->flag) {
            call.named.emplace_back(name, inline_value ? value : "true");
            continue;
        }
        if (!inline_value) {
            if (index + 1 >= tokens.size()) {
                return Failure{ExitCode::Usage,
                               "missing_option_value",
                               "--" + name + " needs a value",
                               {},
                               {}};
            }
            value = tokens[++index];
        }
        if (!option->options.empty() &&
            std::ranges::find(option->options, value) ==
                option->options.end()) {
            std::string accepted;
            for (const std::string& entry : option->options) {
                if (!accepted.empty()) {
                    accepted += ", ";
                }
                accepted += entry;
            }
            std::string message = "--";
            message += name;
            message += " takes one of ";
            message += accepted;
            return Failure{ExitCode::Usage,
                           "bad_option_value",
                           std::move(message),
                           {},
                           {}};
        }
        call.named.emplace_back(name, value);
    }
    return std::nullopt;
}

/**
 * @brief Checks the positional argument count against the command's
 * specification.
 * @param command The command.
 * @param call The parsed invocation.
 * @return A usage failure when arguments are missing or surplus.
 */
[[nodiscard]] std::optional<Failure> check_arity(const CommandSpec& command,
                                                 const Invocation& call) {
    std::size_t required = 0;
    bool variadic = false;
    for (const ArgumentSpec& argument : command.arguments) {
        if (argument.required) {
            ++required;
        }
        variadic = variadic || argument.variadic;
    }
    if (call.count() < required) {
        return Failure{ExitCode::Usage,
                       "missing_argument",
                       command.name() + " needs " +
                           command.arguments[call.count()].name,
                       {},
                       {}};
    }
    if (!variadic && call.count() > command.arguments.size()) {
        return Failure{ExitCode::Usage,
                       "too_many_arguments",
                       command.name() + " takes " +
                           std::to_string(command.arguments.size()) +
                           " argument(s)",
                       {},
                       {}};
    }
    return std::nullopt;
}

/**
 * @brief Fills the options from the environment and the global flags of a call.
 * @param options Receives the format, dry-run, attach, color and session
 * settings.
 * @param call The parsed invocation.
 * @param interactive Whether standard output is a terminal.
 */
void apply_global_options(Options& options, const Invocation& call,
                          bool interactive) {
    const Environment environment = read_environment();
    options.format = interactive ? Format::Human : Format::Tsv;
    if (!environment.format.empty()) {
        static_cast<void>(format_from_key(environment.format, options.format));
    }
    if (const std::string* chosen = call.option("format"); chosen != nullptr) {
        options.format_chosen = format_from_key(*chosen, options.format);
    }
    options.dry_run = call.flag("dry-run");
    options.attach = call.flag("attach");
    options.color =
        !call.flag("no-color") && environment.no_color.empty() && interactive;
    options.session = call.option_or("session", environment.session);
}

} // namespace

Resolved resolve_command(std::span<const std::string> tokens) {
    Resolved resolved;
    if (tokens.empty()) {
        resolved.failure = Failure{ExitCode::Usage,
                                   "no_command",
                                   "Name a command; voxel help lists them",
                                   {},
                                   {}};
        return resolved;
    }
    const std::string& noun = tokens.front();
    std::size_t first_argument = 1;
    resolved.command = find_command(noun, {});
    if (resolved.command == nullptr) {
        if (tokens.size() > 1 && !tokens[1].starts_with("-")) {
            resolved.command = find_command(noun, tokens[1]);
            first_argument = 2;
        }
        if (resolved.command == nullptr) {
            const std::string verbs = known_verbs(noun);
            std::string message;
            if (verbs.empty()) {
                message = "There is no command ";
                message += noun;
                message += "; voxel help lists them";
            } else {
                message = noun;
                message += " takes one of ";
                message += verbs;
            }
            resolved.failure = Failure{
                ExitCode::Usage, "unknown_command", std::move(message), {}, {}};
            return resolved;
        }
    }
    const std::span<const std::string> rest{
        tokens.begin() + static_cast<std::ptrdiff_t>(first_argument),
        tokens.end()};
    resolved.failure = read_options(*resolved.command, rest, resolved.call);
    return resolved;
}

OpResult run_line(Context& context, std::span<const std::string> tokens) {
    const Resolved resolved = resolve_command(tokens);
    if (resolved.failure.has_value()) {
        return failed(resolved.failure->code, resolved.failure->error,
                      resolved.failure->message, resolved.failure->address,
                      resolved.failure->property);
    }
    if (resolved.command->noun == "apply") {
        return failed(ExitCode::Usage, "nested_apply",
                      "A batch cannot contain apply");
    }
    if (const std::optional<Failure> problem =
            check_arity(*resolved.command, resolved.call);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    return resolved.command->run(context, resolved.call);
}

Execution execute(std::span<const std::string> arguments,
                  const std::filesystem::path& working_directory,
                  bool interactive, const Context::Listener& listener) {
    Options options;
    options.format = interactive ? Format::Human : Format::Tsv;

    std::vector<std::string> tokens{arguments.begin(), arguments.end()};
    if (tokens.empty()) {
        tokens.emplace_back("help");
    }
    if (tokens.front() == "--help" || tokens.front() == "-h") {
        tokens.front() = "help";
    }
    if (tokens.front() == "--version" || tokens.front() == "-v") {
        tokens.front() = "version";
    }

    Execution execution;
    execution.options = options;
    if (tokens.front().starts_with("-")) {
        execution.result = failed(ExitCode::Usage, "no_command",
                                  "Name a command; voxel help lists them");
        return execution;
    }

    const Resolved resolved = resolve_command(tokens);
    apply_global_options(options, resolved.call, interactive);
    execution.options = options;
    if (resolved.failure.has_value()) {
        execution.result =
            failed(resolved.failure->code, resolved.failure->error,
                   resolved.failure->message, resolved.failure->address,
                   resolved.failure->property);
        return execution;
    }

    if (resolved.call.flag("help")) {
        Invocation help_call;
        help_call.arguments.push_back(resolved.command->noun);
        if (!resolved.command->verb.empty()) {
            help_call.arguments.push_back(resolved.command->verb);
        }
        Context help_context{working_directory, options};
        execution.result = show_help(help_context, help_call);
        return execution;
    }

    if (const std::optional<Failure> problem =
            check_arity(*resolved.command, resolved.call);
        problem.has_value()) {
        execution.result =
            failed(problem->code, problem->error, problem->message,
                   problem->address, problem->property);
        return execution;
    }

    Context context{working_directory, options};
    if (listener) {
        context.set_listener(listener);
    }
    if (resolved.command->needs_project) {
        if (const std::optional<Failure> problem =
                context.open(resolved.command->schema);
            problem.has_value()) {
            execution.result =
                failed(problem->code, problem->error, problem->message,
                       problem->address, problem->property);
            return execution;
        }
    }
    if (options.attach && resolved.command->needs_project) {
        if (const std::optional<Failure> problem = context.attach();
            problem.has_value()) {
            execution.result =
                failed(problem->code, problem->error, problem->message,
                       problem->address, problem->property);
            return execution;
        }
    }
    ProjectLock lock;
    if (resolved.command->mutating && resolved.command->needs_project &&
        !options.dry_run && !options.attach) {
        if (const std::optional<Failure> problem = lock.acquire(context.root());
            problem.has_value()) {
            execution.result =
                failed(problem->code, problem->error, problem->message,
                       problem->address, problem->property);
            return execution;
        }
    }
    execution.result = resolved.command->run(context, resolved.call);
    return execution;
}

} // namespace voxel::cli
