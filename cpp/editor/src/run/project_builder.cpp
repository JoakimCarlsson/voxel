#include "run/project_builder.hpp"

#include "app/console_log.hpp"

#include <charconv>
#include <cstddef>
#include <optional>
#include <string>
#include <system_error>
#include <utility>

namespace voxel::editor {

ProjectBuilder::ProjectBuilder() = default;

ProjectBuilder::~ProjectBuilder() = default;

bool ProjectBuilder::running() const noexcept {
    return running_;
}

const std::string& ProjectBuilder::status() const noexcept {
    return status_;
}

int ProjectBuilder::done() const noexcept {
    return done_;
}

int ProjectBuilder::total() const noexcept {
    return total_;
}

float ProjectBuilder::fraction() const noexcept {
    if (total_ <= 0) {
        return -1.0F;
    }
    return static_cast<float>(done_) / static_cast<float>(total_);
}

namespace {

/**
 * @brief Finds the last ninja `[done/total]` marker in a chunk of output.
 * @param chunk Output text.
 * @return The counts, or nullopt when there is no valid marker.
 */
[[nodiscard]] std::optional<std::pair<int, int>>
last_ninja_progress(std::string_view chunk) {
    std::optional<std::pair<int, int>> found;
    for (std::size_t open = chunk.find('['); open != std::string_view::npos;
         open = chunk.find('[', open + 1)) {
        const std::size_t slash = chunk.find('/', open + 1);
        const std::size_t close = chunk.find(']', open + 1);
        if (slash == std::string_view::npos ||
            close == std::string_view::npos || slash > close) {
            continue;
        }
        int done = 0;
        int total = 0;
        const char* first = chunk.data() + open + 1;
        const char* middle = chunk.data() + slash + 1;
        if (std::from_chars(first, chunk.data() + slash, done).ec !=
                std::errc{} ||
            std::from_chars(middle, chunk.data() + close, total).ec !=
                std::errc{}) {
            continue;
        }
        if (total > 0 && done >= 0 && done <= total) {
            found = std::pair{done, total};
        }
    }
    return found;
}
} // namespace

void ProjectBuilder::track_progress(std::string_view chunk) {
    if (const auto progress = last_ninja_progress(chunk)) {
        done_ = progress->first;
        total_ = progress->second;
    }
}

bool ProjectBuilder::take_succeeded() noexcept {
    const bool value = succeeded_;
    succeeded_ = false;
    return value;
}

bool ProjectBuilder::start(const std::filesystem::path& root,
                           const ProjectSettings& settings,
                           ConsoleLog& console) {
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

    steps_ = project_build_steps(root, settings);
    step_ = 0;
    succeeded_ = false;
    done_ = 0;
    total_ = 0;
    status_.clear();
    if (steps_.empty()) {
        return false;
    }
    console.info("Building " + settings.name);
    running_ = true;
    if (!start_step(console)) {
        finish(console, false);
        return false;
    }
    return true;
}

bool ProjectBuilder::start_step(ConsoleLog& console) {
    const ProjectBuildStep& step = steps_[step_];
    status_ = step.description;
    done_ = 0;
    total_ = 0;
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
    status_.clear();
    done_ = 0;
    total_ = 0;
    if (ok) {
        console.success("Project built");
    }
}

void ProjectBuilder::poll(ConsoleLog& console) {
    if (!running_ || process_ == nullptr) {
        return;
    }
    const std::string chunk = process_->take_output();
    track_progress(chunk);
    console.append_stream(LogLevel::Game, chunk);
    const std::optional<int> code = process_->exit_code();
    if (!code.has_value()) {
        return;
    }
    const std::string tail = process_->take_output();
    track_progress(tail);
    console.append_stream(LogLevel::Game, tail);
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
