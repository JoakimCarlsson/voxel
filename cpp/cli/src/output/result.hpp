#pragma once

#include "output/value.hpp"

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::cli {

/** @brief The process exit codes of the voxel command. */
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

/**
 * @brief Returns the human-readable meaning of an exit code.
 * @param code The exit code.
 * @return The meaning, or "unknown" for a value outside the enumeration.
 */
[[nodiscard]] std::string_view exit_code_meaning(ExitCode code) noexcept;

/**
 * @brief Why a command failed: the exit code, a stable error key, a message and
 * the address and property involved.
 */
struct Failure {
    ExitCode code{ExitCode::General};
    std::string error;
    std::string message;
    std::string address;
    std::string property;
};

/** @brief How a result's value is laid out when rendered. */
enum class Shape : std::uint8_t { Fields, Rows, Tree, Lines, None };

/**
 * @brief The outcome of a command: a shaped value with its events, or a
 * failure.
 */
struct OpResult {
    Shape shape{Shape::Fields};
    Value value{};
    std::vector<Value> events;
    std::optional<Failure> failure;

    /** @brief Reports whether the command succeeded. */
    [[nodiscard]] bool ok() const noexcept {
        return !failure.has_value();
    }
    /** @brief Returns the failure's exit code, or Success. */
    [[nodiscard]] ExitCode code() const noexcept {
        return failure.has_value() ? failure->code : ExitCode::Success;
    }
    /** @brief Returns the failure's error key, or an empty view on success. */
    [[nodiscard]] std::string_view error_key() const noexcept {
        return failure.has_value() ? std::string_view{failure->error}
                                   : std::string_view{};
    }
    /** @brief Returns the failure's message, or an empty view on success. */
    [[nodiscard]] std::string_view error_message() const noexcept {
        return failure.has_value() ? std::string_view{failure->message}
                                   : std::string_view{};
    }
};

/**
 * @brief Builds a failed result without an address or property.
 * @param code The exit code.
 * @param error The stable error key.
 * @param message The human-readable message.
 */
[[nodiscard]] OpResult failed(ExitCode code, std::string error,
                              std::string message);
/**
 * @brief Builds a failed result.
 * @param code The exit code.
 * @param error The stable error key.
 * @param message The human-readable message.
 * @param address The document or entity address involved.
 * @param property The property involved.
 */
[[nodiscard]] OpResult failed(ExitCode code, std::string error,
                              std::string message, std::string address,
                              std::string property);
/**
 * @brief Builds a successful result shown as name and value pairs.
 * @param value An object of fields.
 */
[[nodiscard]] OpResult fields(Value value);
/**
 * @brief Builds a successful result shown as a table.
 * @param value An array of row objects.
 */
[[nodiscard]] OpResult rows(Value value);
/**
 * @brief Builds a successful result shown as an indented tree.
 * @param value An array of nodes with label, detail and children.
 */
[[nodiscard]] OpResult tree(Value value);
/**
 * @brief Builds a successful result shown as plain lines.
 * @param value An array of scalar values.
 */
[[nodiscard]] OpResult lines(Value value);

} // namespace voxel::cli
