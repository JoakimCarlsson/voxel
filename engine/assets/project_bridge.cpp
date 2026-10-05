#include "assets/project_bridge.hpp"

#include <algorithm>
#include <stdexcept>
#include <string>

namespace voxel {
namespace {

/** Bytes of the first answer buffer, grown when Rust asks for more. */
constexpr std::size_t initial_answer_capacity = 4096;
/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 1024;

} // namespace

std::vector<std::uint8_t> project_call(ProjectOp op, std::uint64_t handle,
                                       const ByteWriter& request) {
    const std::vector<std::uint8_t>& bytes = request.bytes();
    std::vector<std::uint8_t> answer(
        std::max(initial_answer_capacity, bytes.size() * 2U));
    std::string message(message_capacity, '\0');
    VoxelProjectBuffer output{answer.data(), answer.size(), 0};
    VoxelProjectBuffer error{reinterpret_cast<std::uint8_t*>(message.data()),
                             message.size(), 0};
    std::int32_t status =
        voxel_project_call(static_cast<std::uint32_t>(op), handle, bytes.data(),
                           bytes.size(), &output, &error);
    if (status == voxel_document_buffer_too_small) {
        answer.assign(output.length, 0);
        output = VoxelProjectBuffer{answer.data(), answer.size(), 0};
        status =
            voxel_project_call(static_cast<std::uint32_t>(op), handle,
                               bytes.data(), bytes.size(), &output, &error);
    }
    if (status != voxel_document_ok) {
        message.resize(std::min(error.length, message.size()));
        throw std::runtime_error{message};
    }
    answer.resize(output.length);
    return answer;
}

std::vector<std::uint8_t> project_call(ProjectOp op,
                                       const ByteWriter& request) {
    return project_call(op, 0, request);
}

ProjectResult get_outcome(ByteReader& in) {
    ProjectResult result;
    result.ok = in.boolean();
    result.message = in.string();
    return result;
}

ProjectResult project_outcome(ProjectOp op, const ByteWriter& request) {
    try {
        const std::vector<std::uint8_t> answer = project_call(op, request);
        ByteReader reader{answer};
        return get_outcome(reader);
    } catch (const std::exception& problem) {
        return {false, problem.what()};
    }
}

} // namespace voxel
