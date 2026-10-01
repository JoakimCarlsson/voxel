#include <SDL3/SDL.h>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>
#include <voxel/process.hpp>

namespace voxel {
namespace {

constexpr std::size_t read_chunk = 4096;

} // namespace

/** Private state of a child process: handle, captured output and the reader
 * thread. */
struct Process::Impl {
    SDL_Process* process{};
    std::string error;
    std::thread reader;
    std::mutex output_mutex;
    std::string output;
    std::atomic<bool> draining{true};
    std::atomic<bool> exited{false};
    int exit_code{};
};

Process::Process(const ProcessConfig& config)
    : impl_{std::make_unique<Impl>()} {
    std::vector<std::string> storage;
    storage.push_back(config.executable.string());
    for (const std::string& argument : config.arguments) {
        storage.push_back(argument);
    }
    std::vector<const char*> args;
    args.reserve(storage.size() + 1);
    for (const std::string& value : storage) {
        args.push_back(value.c_str());
    }
    args.push_back(nullptr);

    const std::string working_directory = config.working_directory.string();
    const SDL_PropertiesID properties = SDL_CreateProperties();
    if (properties == 0) {
        impl_->error = SDL_GetError();
        return;
    }
    SDL_SetPointerProperty(properties, SDL_PROP_PROCESS_CREATE_ARGS_POINTER,
                           static_cast<void*>(args.data()));
    if (!working_directory.empty()) {
        SDL_SetStringProperty(properties,
                              SDL_PROP_PROCESS_CREATE_WORKING_DIRECTORY_STRING,
                              working_directory.c_str());
    }
    SDL_SetNumberProperty(properties, SDL_PROP_PROCESS_CREATE_STDOUT_NUMBER,
                          SDL_PROCESS_STDIO_APP);
    SDL_SetBooleanProperty(
        properties, SDL_PROP_PROCESS_CREATE_STDERR_TO_STDOUT_BOOLEAN, true);
    impl_->process = SDL_CreateProcessWithProperties(properties);
    SDL_DestroyProperties(properties);
    if (impl_->process == nullptr) {
        impl_->error = SDL_GetError();
        return;
    }

    SDL_IOStream* stream = SDL_GetProcessOutput(impl_->process);
    if (stream == nullptr) {
        return;
    }
    impl_->reader = std::thread{[impl = impl_.get(), stream]() {
        std::vector<char> buffer(read_chunk);
        while (impl->draining.load(std::memory_order_relaxed)) {
            const std::size_t read =
                SDL_ReadIO(stream, buffer.data(), buffer.size());
            if (read == 0) {
                if (SDL_GetIOStatus(stream) == SDL_IO_STATUS_NOT_READY) {
                    SDL_Delay(10);
                    continue;
                }
                break;
            }
            const std::lock_guard<std::mutex> lock{impl->output_mutex};
            impl->output.append(buffer.data(), read);
        }
    }};
}

Process::~Process() {
    if (impl_ == nullptr) {
        return;
    }
    impl_->draining.store(false, std::memory_order_relaxed);
    if (impl_->process != nullptr) {
        static_cast<void>(SDL_KillProcess(impl_->process, true));
        static_cast<void>(SDL_WaitProcess(impl_->process, true, nullptr));
    }
    if (impl_->reader.joinable()) {
        impl_->reader.join();
    }
    if (impl_->process != nullptr) {
        SDL_DestroyProcess(impl_->process);
    }
}

Process::Process(Process&&) noexcept = default;
Process& Process::operator=(Process&&) noexcept = default;

bool Process::started() const noexcept {
    return impl_ != nullptr && impl_->process != nullptr;
}

std::uint64_t Process::id() const noexcept {
    if (!started()) {
        return 0;
    }
    const SDL_PropertiesID properties =
        SDL_GetProcessProperties(impl_->process);
    if (properties == 0) {
        return 0;
    }
    return static_cast<std::uint64_t>(
        SDL_GetNumberProperty(properties, SDL_PROP_PROCESS_PID_NUMBER, 0));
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
    if (impl_->exited.load(std::memory_order_relaxed)) {
        return impl_->exit_code;
    }
    int code = 0;
    if (!SDL_WaitProcess(impl_->process, false, &code)) {
        return std::nullopt;
    }
    impl_->exit_code = code;
    impl_->exited.store(true, std::memory_order_relaxed);
    return code;
}

std::string Process::take_output() {
    if (impl_ == nullptr) {
        return {};
    }
    const std::lock_guard<std::mutex> lock{impl_->output_mutex};
    std::string value;
    value.swap(impl_->output);
    return value;
}

void Process::drain() {
    if (impl_ == nullptr || !impl_->reader.joinable()) {
        return;
    }
    impl_->reader.join();
}

void Process::kill(bool force) {
    if (!started()) {
        return;
    }
    static_cast<void>(SDL_KillProcess(impl_->process, force));
}

} // namespace voxel
