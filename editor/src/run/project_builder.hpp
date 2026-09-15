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

class ProjectBuilder final {
  public:
    ProjectBuilder();
    ~ProjectBuilder();

    ProjectBuilder(const ProjectBuilder&) = delete;
    ProjectBuilder& operator=(const ProjectBuilder&) = delete;

    bool start(const std::filesystem::path& root,
               const ProjectSettings& settings, ConsoleLog& console);
    void poll(ConsoleLog& console);
    void cancel(ConsoleLog& console);

    [[nodiscard]] bool running() const noexcept;
    [[nodiscard]] const std::string& status() const noexcept;
    [[nodiscard]] float fraction() const noexcept;
    [[nodiscard]] int done() const noexcept;
    [[nodiscard]] int total() const noexcept;
    [[nodiscard]] bool take_succeeded() noexcept;

  private:
    bool start_step(ConsoleLog& console);
    void track_progress(std::string_view chunk);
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
