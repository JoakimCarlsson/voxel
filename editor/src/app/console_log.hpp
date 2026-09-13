#pragma once

#include <cstddef>
#include <cstdint>
#include <deque>
#include <string>
#include <string_view>

namespace voxel::editor {

enum class LogLevel : std::uint8_t { Info, Success, Warning, Error, Game };

struct LogLine {
    LogLevel level{LogLevel::Info};
    std::string text;
};

class ConsoleLog final {
  public:
    void add(LogLevel level, std::string text);
    void info(std::string text);
    void success(std::string text);
    void warning(std::string text);
    void error(std::string text);
    void append_stream(LogLevel level, std::string_view chunk);
    void clear() noexcept;

    [[nodiscard]] const std::deque<LogLine>& lines() const noexcept;
    [[nodiscard]] std::uint64_t revision() const noexcept;
    [[nodiscard]] std::size_t error_count() const noexcept;

  private:
    static constexpr std::size_t max_lines = 2000;

    std::deque<LogLine> lines_;
    std::string partial_;
    std::uint64_t revision_{};
    std::size_t error_count_{};
};

} // namespace voxel::editor
