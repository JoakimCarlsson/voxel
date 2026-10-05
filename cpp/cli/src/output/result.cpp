#include "output/result.hpp"

#include <utility>

namespace voxel::cli {

std::string_view exit_code_meaning(ExitCode code) noexcept {
    switch (code) {
    case ExitCode::Success:
        return "success";
    case ExitCode::General:
        return "general error";
    case ExitCode::Usage:
        return "usage error";
    case ExitCode::NoProject:
        return "no project, or the path is not a project";
    case ExitCode::Document:
        return "document rejected";
    case ExitCode::Validation:
        return "validation failed";
    case ExitCode::Operation:
        return "operation failed";
    case ExitCode::NoSession:
        return "no running editor to attach to, or it refused";
    case ExitCode::TestsFailed:
        return "tests ran and failed";
    case ExitCode::Locked:
        return "the project is locked by another voxel that is still alive";
    case ExitCode::Interrupted:
        return "interrupted";
    case ExitCode::Terminated:
        return "terminated";
    }
    return "unknown";
}

OpResult failed(ExitCode code, std::string error, std::string message) {
    return failed(code, std::move(error), std::move(message), {}, {});
}

OpResult failed(ExitCode code, std::string error, std::string message,
                std::string address, std::string property) {
    OpResult result;
    result.shape = Shape::None;
    result.failure = Failure{code, std::move(error), std::move(message),
                             std::move(address), std::move(property)};
    return result;
}

OpResult fields(Value value) {
    OpResult result;
    result.shape = Shape::Fields;
    result.value = std::move(value);
    return result;
}

OpResult rows(Value value) {
    OpResult result;
    result.shape = Shape::Rows;
    result.value = std::move(value);
    return result;
}

OpResult tree(Value value) {
    OpResult result;
    result.shape = Shape::Tree;
    result.value = std::move(value);
    return result;
}

OpResult lines(Value value) {
    OpResult result;
    result.shape = Shape::Lines;
    result.value = std::move(value);
    return result;
}

} // namespace voxel::cli
