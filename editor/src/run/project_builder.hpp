#pragma once

#include <cstddef>
#include <filesystem>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {

class ConsoleLog;

/** @brief Builds the project's game as a sequence of external processes,
 * reporting progress parsed from their output. */
class ProjectBuilder final {
  public:
    /** @brief Creates an idle builder. */
    ProjectBuilder();
    /** @brief Destroys the builder. */
    ~ProjectBuilder();

    ProjectBuilder(const ProjectBuilder&) = delete;
    ProjectBuilder& operator=(const ProjectBuilder&) = delete;

    /**
     * @brief Starts the project's build steps.
     * @param root Project root directory.
     * @param settings Project settings.
     * @param console Console receiving status and errors.
     * @return False when a build is running, the project has no CMakeLists.txt
     * or the first step failed to start.
     */
    bool start(const std::filesystem::path& root,
               const ProjectSettings& settings, ConsoleLog& console);
    /**
     * @brief Drains the current step's output into the console and moves to the
     * next step or finishes when it exits.
     * @param console Console receiving output and status.
     */
    void poll(ConsoleLog& console);
    /**
     * @brief Kills the running build, if any.
     * @param console Console receiving the status line.
     */
    void cancel(ConsoleLog& console);

    /** @brief Tells whether a build is running. */
    [[nodiscard]] bool running() const noexcept;
    /** @brief Returns the description of the running step. */
    [[nodiscard]] const std::string& status() const noexcept;
    /** @brief Returns the progress of the running step in 0 through 1, or -1
     * when unknown. */
    [[nodiscard]] float fraction() const noexcept;
    /** @brief Returns the number of finished build actions of the running step.
     */
    [[nodiscard]] int done() const noexcept;
    /** @brief Returns the number of build actions of the running step, or 0
     * when unknown. */
    [[nodiscard]] int total() const noexcept;
    /** @brief Returns whether a build finished successfully since the last call
     * and clears that flag. */
    [[nodiscard]] bool take_succeeded() noexcept;

  private:
    /**
     * @brief Starts the process of the current step.
     * @param console Console receiving status and errors.
     * @return False when the process failed to start.
     */
    bool start_step(ConsoleLog& console);
    /**
     * @brief Updates the progress counters from the last ninja progress marker
     * in the output.
     * @param chunk Output text.
     */
    void track_progress(std::string_view chunk);
    /**
     * @brief Ends the build and resets its state.
     * @param console Console receiving the success message.
     * @param ok Whether every step succeeded.
     */
    void finish(ConsoleLog& console, bool ok);

    std::unique_ptr<Process> process_;
    std::vector<ProjectBuildStep> steps_;
    std::size_t step_{};
    bool running_{false};
    bool succeeded_{false};
    std::string status_;
    int done_{};
    int total_{};
};
} // namespace voxel::editor
