#pragma once

#include "run/profile_feed.hpp"

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>
#include <voxel/process.hpp>

namespace voxel::editor {

class ConsoleLog;

/** @brief What to run when launching the game: program, working directory,
 * arguments, optional profile capture and optional window to embed into. */
struct LaunchRequest {
    std::filesystem::path executable;
    std::filesystem::path working_directory;
    std::vector<std::string> arguments;
    std::filesystem::path profile;
    std::uintptr_t embed_handle{};
};

/** @brief Runs the project's game as a separate process, drains its output into
 * the console, optionally embeds its window and feeds its profile capture. */
class GameLauncher final {
  public:
    /** @brief Creates a launcher with no game running. */
    GameLauncher();
    /** @brief Releases any embedded window. */
    ~GameLauncher();

    GameLauncher(const GameLauncher&) = delete;
    GameLauncher& operator=(const GameLauncher&) = delete;

    /**
     * @brief Starts the game, appending `--wid` when embedding and `--profile`
     * when profiling.
     * @param request What to run.
     * @param console Console receiving status and errors.
     * @return False when a game is already running, the executable is missing
     * or the process failed to start.
     */
    bool launch(const LaunchRequest& request, ConsoleLog& console);
    /**
     * @brief Asks the running game to terminate; the exit is reported by poll.
     * @param console Console receiving the status line.
     */
    void stop(ConsoleLog& console);
    /**
     * @brief Drains the game's output into the console, reads new profile data
     * and reports the exit once the process ended.
     * @param console Console receiving output and status.
     */
    void poll(ConsoleLog& console);

    /** @brief Tells whether the game process is running. */
    [[nodiscard]] bool running() const noexcept;
    /** @brief Returns the id of the game process while it runs, otherwise 0. */
    [[nodiscard]] std::uint64_t process_id() const noexcept;
    /** @brief Tells whether the game's window is embedded in the editor window.
     */
    [[nodiscard]] bool embedded() const noexcept;
    /** @brief Returns the feed of the game's profile capture. */
    [[nodiscard]] ProfileFeed& profile() noexcept {
        return profile_;
    }

  private:
    /** @brief Releases the embedded window and forgets the process id. */
    void release();

    std::unique_ptr<Process> process_;
    ProfileFeed profile_;
    std::uint64_t process_id_{};
    bool running_{false};
    bool embedded_{false};
};

/**
 * @brief Splits a command line on spaces and tabs, treating double quotes as
 * grouping and dropping them.
 * @param line Command line text.
 */
[[nodiscard]] std::vector<std::string> split_arguments(const std::string& line);

} // namespace voxel::editor
