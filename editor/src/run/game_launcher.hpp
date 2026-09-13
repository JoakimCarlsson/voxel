#pragma once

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

  private:
    std::unique_ptr<Process> process_;
    bool running_{false};
};

[[nodiscard]] std::vector<std::string> split_arguments(const std::string& line);

} // namespace voxel::editor
