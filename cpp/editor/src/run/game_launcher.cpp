#include "run/game_launcher.hpp"

#include "app/console_log.hpp"

#include <system_error>
#include <utility>
#include <voxel/desktop.hpp>

namespace voxel::editor {

GameLauncher::GameLauncher() = default;

GameLauncher::~GameLauncher() {
    release();
}

void GameLauncher::release() {
    if (process_id_ != 0) {
        release_embedded_window(process_id_);
        process_id_ = 0;
    }
    embedded_ = false;
}

std::uint64_t GameLauncher::process_id() const noexcept {
    return process_id_;
}

bool GameLauncher::embedded() const noexcept {
    return embedded_;
}

std::vector<std::string> split_arguments(const std::string& line) {
    std::vector<std::string> arguments;
    std::string current;
    bool quoted = false;
    for (const char character : line) {
        if (character == '"') {
            quoted = !quoted;
            continue;
        }
        if (!quoted && (character == ' ' || character == '\t')) {
            if (!current.empty()) {
                arguments.push_back(std::move(current));
                current.clear();
            }
            continue;
        }
        current.push_back(character);
    }
    if (!current.empty()) {
        arguments.push_back(std::move(current));
    }
    return arguments;
}

bool GameLauncher::launch(const LaunchRequest& request, ConsoleLog& console) {
    if (running_) {
        console.warning("The game is already running");
        return false;
    }
    if (request.executable.empty()) {
        console.error("No game executable is configured for this project");
        return false;
    }
    std::error_code failure;
    if (!std::filesystem::exists(request.executable, failure)) {
        console.error("Game executable not found: " +
                      request.executable.string());
        return false;
    }

    ProcessConfig config;
    config.executable = request.executable;
    config.arguments = request.arguments;
    if (request.embed_handle != 0 && embedding_supported()) {
        config.arguments.emplace_back("--wid");
        config.arguments.push_back(std::to_string(request.embed_handle));
        embedded_ = true;
    }
    if (!request.profile.empty()) {
        config.arguments.emplace_back("--profile");
        config.arguments.push_back(request.profile.string());
        profile_.follow(request.profile);
    }
    config.working_directory = request.working_directory;
    process_ = std::make_unique<Process>(config);
    if (!process_->started()) {
        console.error("Could not start the game: " + process_->error());
        process_.reset();
        embedded_ = false;
        return false;
    }
    running_ = true;
    process_id_ = process_->id();
    console.success("Launched " + request.executable.filename().string());
    return true;
}

void GameLauncher::stop(ConsoleLog& console) {
    if (!running_) {
        return;
    }
    process_->kill(true);
    console.info("Stopping the game");
}

void GameLauncher::poll(ConsoleLog& console) {
    if (process_ == nullptr) {
        return;
    }
    console.append_stream(LogLevel::Game, process_->take_output());
    profile_.poll();
    if (!running_) {
        return;
    }
    const std::optional<int> code = process_->exit_code();
    if (!code.has_value()) {
        return;
    }
    running_ = false;
    release();
    console.append_stream(LogLevel::Game, process_->take_output());
    profile_.poll();
    profile_.stop_following();
    if (*code == 0) {
        console.success("The game exited cleanly");
    } else {
        console.error("The game exited with code " + std::to_string(*code));
    }
}

bool GameLauncher::running() const noexcept {
    return running_;
}

} // namespace voxel::editor
