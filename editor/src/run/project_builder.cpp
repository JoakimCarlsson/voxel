#include "run/project_builder.hpp"

#include "app/console_log.hpp"

#include <string>
#include <system_error>
#include <utility>

namespace voxel::editor {

ProjectBuilder::ProjectBuilder() = default;

ProjectBuilder::~ProjectBuilder() = default;

bool ProjectBuilder::running() const noexcept {
    return running_;
}

bool ProjectBuilder::take_succeeded() noexcept {
    const bool value = succeeded_;
    succeeded_ = false;
    return value;
}

bool ProjectBuilder::start(const std::filesystem::path& root,
                           const std::string& name, ConsoleLog& console) {
    if (running_) {
        console.warning("A build is already running");
        return false;
    }
    if (root.empty()) {
        console.error("No project is open");
        return false;
    }
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        console.error("This project has no CMakeLists.txt to build");
        return false;
    }

    steps_ = project_build_steps(root);
    step_ = 0;
    succeeded_ = false;
    if (steps_.empty()) {
        return false;
    }
    console.info("Building " + name);
    running_ = true;
    if (!start_step(console)) {
        finish(console, false);
        return false;
    }
    return true;
}

bool ProjectBuilder::start_step(ConsoleLog& console) {
    const ProjectBuildStep& step = steps_[step_];
    console.info(step.description + " " + step.process.executable.string());
    process_ = std::make_unique<Process>(step.process);
    if (!process_->started()) {
        console.error(step.failure_message + ": " + process_->error());
        process_.reset();
        return false;
    }
    return true;
}

void ProjectBuilder::finish(ConsoleLog& console, bool ok) {
    process_.reset();
    steps_.clear();
    step_ = 0;
    running_ = false;
    succeeded_ = ok;
    if (ok) {
        console.success("Project built");
    }
}

void ProjectBuilder::poll(ConsoleLog& console) {
    if (!running_ || process_ == nullptr) {
        return;
    }
    console.append_stream(LogLevel::Game, process_->take_output());
    const std::optional<int> code = process_->exit_code();
    if (!code.has_value()) {
        return;
    }
    console.append_stream(LogLevel::Game, process_->take_output());
    if (*code != 0) {
        console.error(steps_[step_].failure_message);
        finish(console, false);
        return;
    }
    ++step_;
    if (step_ >= steps_.size()) {
        finish(console, true);
        return;
    }
    if (!start_step(console)) {
        finish(console, false);
    }
}

void ProjectBuilder::cancel(ConsoleLog& console) {
    if (!running_) {
        return;
    }
    if (process_ != nullptr) {
        process_->kill(true);
    }
    console.warning("Build cancelled");
    finish(console, false);
}

} // namespace voxel::editor
