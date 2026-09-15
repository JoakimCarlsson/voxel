#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>
#include <voxel/process.hpp>

namespace voxel::editor {

class ConsoleLog;

struct LaunchRequest {
    std::filesystem::path executable;
    std::filesystem::path working_directory;
    std::vector<std::string> arguments;
    std::uintptr_t embed_handle{};
};

class GameLauncher final {
  public:
    GameLauncher();
    ~GameLauncher();

    GameLauncher(const GameLauncher&) = delete;
    GameLauncher& operator=(const GameLauncher&) = delete;

    bool launch(const LaunchRequest& request, ConsoleLog& console);
    void stop(ConsoleLog& console);
    void poll(ConsoleLog& console);

    [[nodiscard]] bool running() const noexcept;
    [[nodiscard]] std::uint64_t process_id() const noexcept;
    [[nodiscard]] bool embedded() const noexcept;

  private:
    void release();

    std::unique_ptr<Process> process_;
    std::uint64_t process_id_{};
    bool running_{false};
    bool embedded_{false};
};

[[nodiscard]] std::vector<std::string> split_arguments(const std::string& line);

} // namespace voxel::editor
