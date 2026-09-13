#include "app/console_log.hpp"

#include <utility>

namespace voxel::editor {

void ConsoleLog::add(LogLevel level, std::string text) {
    lines_.push_back(LogLine{level, std::move(text)});
    if (level == LogLevel::Error) {
        ++error_count_;
    }
    while (lines_.size() > max_lines) {
        if (lines_.front().level == LogLevel::Error && error_count_ > 0) {
            --error_count_;
        }
        lines_.pop_front();
    }
    ++revision_;
}

void ConsoleLog::info(std::string text) {
    add(LogLevel::Info, std::move(text));
}

void ConsoleLog::success(std::string text) {
    add(LogLevel::Success, std::move(text));
}

void ConsoleLog::warning(std::string text) {
    add(LogLevel::Warning, std::move(text));
}

void ConsoleLog::error(std::string text) {
    add(LogLevel::Error, std::move(text));
}

void ConsoleLog::append_stream(LogLevel level, std::string_view chunk) {
    for (const char character : chunk) {
        if (character == '\r') {
            continue;
        }
        if (character == '\n') {
            add(level, std::move(partial_));
            partial_.clear();
            continue;
        }
        partial_.push_back(character);
    }
}

void ConsoleLog::clear() noexcept {
    lines_.clear();
    partial_.clear();
    error_count_ = 0;
    ++revision_;
}

const std::deque<LogLine>& ConsoleLog::lines() const noexcept {
    return lines_;
}

std::uint64_t ConsoleLog::revision() const noexcept {
    return revision_;
}

std::size_t ConsoleLog::error_count() const noexcept {
    return error_count_;
}

} // namespace voxel::editor
