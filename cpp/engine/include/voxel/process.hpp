#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <vector>

namespace voxel {

/** @brief Describes the program, arguments and working directory to launch. */
struct ProcessConfig {
    std::filesystem::path executable;
    std::vector<std::string> arguments;
    std::filesystem::path working_directory;
};

/** @brief A child process whose combined stdout and stderr is captured. */
class Process final {
  public:
    /**
     * @brief Launches the process and starts a thread that collects its output.
     * @param config Executable, arguments and working directory; failure to
     * launch is reported through started() and error().
     */
    explicit Process(const ProcessConfig& config);
    /** @brief Kills the process if it is still running and waits for it. */
    ~Process();

    /** @brief Takes over another process object's child. */
    Process(Process&&) noexcept;
    /** @brief Takes over another process object's child. */
    Process& operator=(Process&&) noexcept;
    /** @brief Copying is disabled. */
    Process(const Process&) = delete;
    /** @brief Copy assignment is disabled. */
    Process& operator=(const Process&) = delete;

    /** @return True when the operating system created the process. */
    [[nodiscard]] bool started() const noexcept;
    /** @return The operating system process id, or 0 when not started. */
    [[nodiscard]] std::uint64_t id() const noexcept;
    /** @return The launch failure message, empty when none occurred. */
    [[nodiscard]] const std::string& error() const noexcept;
    /** @return True while the process has not exited. */
    [[nodiscard]] bool running();
    /** @return The exit code once the process has exited, otherwise empty. */
    [[nodiscard]] std::optional<int> exit_code();
    /** @return The output collected since the previous call, which is cleared.
     */
    [[nodiscard]] std::string take_output();
    /** @brief Blocks until the output stream has been read to its end. */
    void drain();
    /**
     * @brief Asks the process to terminate.
     * @param force Terminate immediately instead of requesting a graceful exit.
     */
    void kill(bool force = false);

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
