#pragma once

#include "output/value.hpp"

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::cli {

enum class ExitCode : std::uint8_t {
    Success = 0,
    General = 1,
    Usage = 2,
    NoProject = 3,
    Document = 4,
    Validation = 5,
    Operation = 6,
    NoSession = 7,
    TestsFailed = 8,
    Locked = 9,
    Interrupted = 130,
    Terminated = 143,
};

[[nodiscard]] std::string_view exit_code_meaning(ExitCode code) noexcept;

struct Failure {
    ExitCode code{ExitCode::General};
    std::string error;
    std::string message;
    std::string address;
    std::string property;
};

enum class Shape : std::uint8_t { Fields, Rows, Tree, Lines, None };

struct OpResult {
    Shape shape{Shape::Fields};
    Value value{};
    std::vector<Value> events;
    std::optional<Failure> failure;

    [[nodiscard]] bool ok() const noexcept {
        return !failure.has_value();
    }
    [[nodiscard]] ExitCode code() const noexcept {
        return failure.has_value() ? failure->code : ExitCode::Success;
    }
    [[nodiscard]] std::string_view error_key() const noexcept {
        return failure.has_value() ? std::string_view{failure->error}
                                   : std::string_view{};
    }
    [[nodiscard]] std::string_view error_message() const noexcept {
        return failure.has_value() ? std::string_view{failure->message}
                                   : std::string_view{};
    }
};

[[nodiscard]] OpResult failed(ExitCode code, std::string error,
                              std::string message);
[[nodiscard]] OpResult failed(ExitCode code, std::string error,
                              std::string message, std::string address,
                              std::string property);
[[nodiscard]] OpResult fields(Value value);
[[nodiscard]] OpResult rows(Value value);
[[nodiscard]] OpResult tree(Value value);
[[nodiscard]] OpResult lines(Value value);

} // namespace voxel::cli
