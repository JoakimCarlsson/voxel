#pragma once

#include "command/context.hpp"
#include "output/result.hpp"

#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::cli {

/** @brief The kind of value an argument or option takes. */
enum class ArgumentType : std::uint8_t {
    String,
    Path,
    Guid,
    Address,
    Integer,
    Number,
    Boolean,
    Enum,
    Assignment,
};

/**
 * @brief Returns the name of an argument type as shown in help and schemas.
 * @param type The argument type.
 * @return The type's key.
 */
[[nodiscard]] std::string_view argument_type_key(ArgumentType type) noexcept;

/** @brief The description of one positional argument of a command. */
struct ArgumentSpec {
    std::string name;
    ArgumentType type{ArgumentType::String};
    std::string description;
    bool required{true};
    bool variadic{false};
};

/** @brief The description of one named option of a command. */
struct OptionSpec {
    std::string name;
    ArgumentType type{ArgumentType::String};
    std::string description;
    std::string default_value;
    std::vector<std::string> options;
    bool flag{false};
};

/** @brief The parsed arguments and options of one command call. */
class Invocation final {
  public:
    std::vector<std::string> arguments;
    std::vector<std::pair<std::string, std::string>> named;

    /**
     * @brief Returns a positional argument.
     * @param index The zero-based position.
     * @return The argument, or an empty view when out of range.
     */
    [[nodiscard]] std::string_view argument(std::size_t index) const noexcept;
    /** @brief Returns the number of positional arguments. */
    [[nodiscard]] std::size_t count() const noexcept;
    /**
     * @brief Looks up an option's value.
     * @param name The option name.
     * @return The value, or null when the option was not given.
     */
    [[nodiscard]] const std::string*
    option(std::string_view name) const noexcept;
    /**
     * @brief Reports whether a flag option was given.
     * @param name The option name.
     */
    [[nodiscard]] bool flag(std::string_view name) const noexcept;
    /**
     * @brief Returns an option's value or a fallback.
     * @param name The option name.
     * @param fallback Returned when the option was not given.
     */
    [[nodiscard]] std::string option_or(std::string_view name,
                                        const std::string& fallback) const;
};

/** @brief The function that executes a command. */
using Run = OpResult (*)(Context&, const Invocation&);

/**
 * @brief One entry of the command table: its name, arguments, options and
 * implementation.
 */
struct CommandSpec {
    std::string noun;
    std::string verb{};
    std::string summary{};
    bool mutating{false};
    bool needs_project{true};
    bool streams{false};
    std::vector<ArgumentSpec> arguments{};
    std::vector<OptionSpec> options{};
    Run run{};
    SchemaPolicy schema{SchemaPolicy::Require};

    /** @brief Returns the command's full name, noun and verb. */
    [[nodiscard]] std::string name() const;
};

/** @brief Returns every command. */
[[nodiscard]] std::span<const CommandSpec> command_table();
/**
 * @brief Finds a command by noun and verb.
 * @param noun The command group.
 * @param verb The action within the group.
 * @return The command, or null when none matches.
 */
[[nodiscard]] const CommandSpec* find_command(std::string_view noun,
                                              std::string_view verb);
/**
 * @brief Lists the commands of one noun.
 * @param noun The command group.
 * @return The matching commands in table order.
 */
[[nodiscard]] std::vector<const CommandSpec*>
commands_for(std::string_view noun);

/** @brief Returns the options accepted by every command. */
[[nodiscard]] std::span<const OptionSpec> global_options();

} // namespace voxel::cli
