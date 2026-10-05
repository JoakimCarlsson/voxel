#include "platform/window/process_bridge.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <vector>
#include <voxel/process.hpp>

namespace voxel {
namespace {

constexpr std::size_t message_capacity = 512;
constexpr std::size_t output_chunk = 4096;

/** @brief Returns the bytes of a string. */
[[nodiscard]] const std::uint8_t* bytes_of(const std::string& text) noexcept {
    return reinterpret_cast<const std::uint8_t*>(text.data());
}

} // namespace

/** Private state of a child process: its token, the launch error and the exit
 * code once known. */
struct Process::Impl {
    std::uint64_t token{};
    std::string error;
    std::optional<int> exit_code;

    Impl() = default;
    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;
    Impl(Impl&&) = delete;
    Impl& operator=(Impl&&) = delete;
    ~Impl() {
        if (token != 0) {
            voxel_process_destroy(token);
        }
    }
};

Process::Process(const ProcessConfig& config)
    : impl_{std::make_unique<Impl>()} {
    const std::string executable = config.executable.string();
    const std::string working_directory = config.working_directory.string();
    std::string arguments;
    for (const std::string& argument : config.arguments) {
        arguments += argument;
        arguments.push_back('\0');
    }
    std::vector<std::uint8_t> message(message_capacity);
    VoxelVoxBuffer buffer{message.data(), message.size(), 0};
    const std::int32_t status = voxel_process_spawn(
        bytes_of(executable), executable.size(), bytes_of(arguments),
        arguments.size(), bytes_of(working_directory), working_directory.size(),
        &impl_->token, &buffer);
    if (status != process_status_ok) {
        impl_->token = 0;
        impl_->error.assign(reinterpret_cast<const char*>(message.data()),
                            std::min(buffer.length, message.size()));
    }
}

Process::~Process() = default;

Process::Process(Process&&) noexcept = default;
Process& Process::operator=(Process&&) noexcept = default;

bool Process::started() const noexcept {
    return impl_ != nullptr && impl_->token != 0;
}

std::uint64_t Process::id() const noexcept {
    return started() ? voxel_process_id(impl_->token) : 0;
}

const std::string& Process::error() const noexcept {
    return impl_->error;
}

bool Process::running() {
    return !exit_code().has_value();
}

std::optional<int> Process::exit_code() {
    if (!started()) {
        return 0;
    }
    if (impl_->exit_code.has_value()) {
        return impl_->exit_code;
    }
    std::int32_t code = 0;
    if (voxel_process_exit_code(impl_->token, &code) != process_status_ok) {
        return std::nullopt;
    }
    impl_->exit_code = code;
    return code;
}

std::string Process::take_output() {
    if (!started()) {
        return {};
    }
    std::string value;
    std::vector<std::uint8_t> chunk(output_chunk);
    std::size_t remaining = 0;
    do {
        VoxelVoxBuffer buffer{chunk.data(), chunk.size(), 0};
        if (voxel_process_take_output(impl_->token, &buffer, &remaining) !=
            process_status_ok) {
            break;
        }
        value.append(reinterpret_cast<const char*>(chunk.data()),
                     std::min(buffer.length, chunk.size()));
    } while (remaining > 0);
    return value;
}

void Process::drain() {
    if (started()) {
        voxel_process_drain(impl_->token);
    }
}

void Process::kill(bool force) {
    if (started()) {
        voxel_process_kill(impl_->token, force ? 1U : 0U);
    }
}

} // namespace voxel
