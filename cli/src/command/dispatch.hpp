#pragma once

#include "command/context.hpp"
#include "command/table.hpp"
#include "output/result.hpp"

#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <vector>

namespace voxel::cli {

/**
 * @brief The outcome of one command line together with the options it ran
 * under.
 */
struct Execution {
    OpResult result;
    Options options;
};

/**
 * @brief A command table entry matched to a token list, or the failure that
 * prevented the match.
 */
struct Resolved {
    const CommandSpec* command{};
    Invocation call;
    std::optional<Failure> failure;
};

/**
 * @brief Matches tokens to a command and parses its arguments and options.
 * @param tokens The command line tokens after global options were removed.
 * @return The command and invocation, or the usage failure.
 */
[[nodiscard]] Resolved resolve_command(std::span<const std::string> tokens);

/**
 * @brief Runs one command line against an existing context.
 * @param context The context to run in.
 * @param tokens The command line tokens.
 * @return The command's result, or its failure.
 */
[[nodiscard]] OpResult run_line(Context& context,
                                std::span<const std::string> tokens);

/**
 * @brief Runs a complete command line: global options, environment, project
 * opening, session attachment and the command.
 * @param arguments The command line arguments.
 * @param working_directory The directory the project is searched from.
 * @param interactive Whether standard output is a terminal.
 * @param listener Receives events while the command runs.
 * @return The result and the effective options.
 */
[[nodiscard]] Execution execute(std::span<const std::string> arguments,
                                const std::filesystem::path& working_directory,
                                bool interactive,
                                const Context::Listener& listener = {});

} // namespace voxel::cli
