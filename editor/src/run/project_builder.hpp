#pragma once

#include <cstddef>
#include <filesystem>
#include <memory>
#include <vector>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {

class ConsoleLog;

// Runs a project build without blocking the frame loop. start() spawns the
// first step, poll() drains its output once per frame and moves on to the next
// step when it exits, so the editor keeps drawing while cmake works.
class ProjectBuilder final {
  public:
    ProjectBuilder();
    ~ProjectBuilder();

    ProjectBuilder(const ProjectBuilder&) = delete;
    ProjectBuilder& operator=(const ProjectBuilder&) = delete;

    bool start(const std::filesystem::path& root, const std::string& name,
               ConsoleLog& console);
    void poll(ConsoleLog& console);
    void cancel(ConsoleLog& console);

    [[nodiscard]] bool running() const noexcept;
    // True on the frame the build finished successfully, so a caller waiting
    // to launch the game can act on it. Consumed by the read.
    [[nodiscard]] bool take_succeeded() noexcept;

  private:
    bool start_step(ConsoleLog& console);
    void finish(ConsoleLog& console, bool ok);

    std::unique_ptr<Process> process_;
    std::vector<ProjectBuildStep> steps_;
    std::size_t step_{};
    bool running_{false};
    bool succeeded_{false};
};

} // namespace voxel::editor
