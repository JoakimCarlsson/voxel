#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <vector>

namespace voxel {

struct ProcessConfig {
    std::filesystem::path executable;
    std::vector<std::string> arguments;
    std::filesystem::path working_directory;
};

class Process final {
  public:
    explicit Process(const ProcessConfig& config);
    ~Process();

    Process(Process&&) noexcept;
    Process& operator=(Process&&) noexcept;
    Process(const Process&) = delete;
    Process& operator=(const Process&) = delete;

    [[nodiscard]] bool started() const noexcept;
    [[nodiscard]] std::uint64_t id() const noexcept;
    [[nodiscard]] const std::string& error() const noexcept;
    [[nodiscard]] bool running();
    [[nodiscard]] std::optional<int> exit_code();
    [[nodiscard]] std::string take_output();
    void drain();
    void kill(bool force = false);

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
