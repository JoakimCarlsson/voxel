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

[[nodiscard]] std::string_view argument_type_key(ArgumentType type) noexcept;

struct ArgumentSpec {
    std::string name;
    ArgumentType type{ArgumentType::String};
    std::string description;
    bool required{true};
    bool variadic{false};
};

struct OptionSpec {
    std::string name;
    ArgumentType type{ArgumentType::String};
    std::string description;
    std::string default_value;
    std::vector<std::string> options;
    bool flag{false};
};

class Invocation final {
  public:
    std::vector<std::string> arguments;
    std::vector<std::pair<std::string, std::string>> named;

    [[nodiscard]] std::string_view argument(std::size_t index) const noexcept;
    [[nodiscard]] std::size_t count() const noexcept;
    [[nodiscard]] const std::string*
    option(std::string_view name) const noexcept;
    [[nodiscard]] bool flag(std::string_view name) const noexcept;
    [[nodiscard]] std::string option_or(std::string_view name,
                                        const std::string& fallback) const;
};

using Run = OpResult (*)(Context&, const Invocation&);

struct CommandSpec {
    std::string noun;
    std::string verb;
    std::string summary;
    bool mutating{false};
    bool needs_project{true};
    bool streams{false};
    std::vector<ArgumentSpec> arguments;
    std::vector<OptionSpec> options;
    Run run{};
    SchemaPolicy schema{SchemaPolicy::Require};

    [[nodiscard]] std::string name() const;
};

[[nodiscard]] std::span<const CommandSpec> command_table();
[[nodiscard]] const CommandSpec* find_command(std::string_view noun,
                                              std::string_view verb);
[[nodiscard]] std::vector<const CommandSpec*>
commands_for(std::string_view noun);

[[nodiscard]] std::span<const OptionSpec> global_options();

} // namespace voxel::cli
