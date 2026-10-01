#pragma once

#include <cstddef>
#include <cstdint>
#include <deque>
#include <string>
#include <string_view>

namespace voxel::editor {

/** @brief Severity or origin of a console line. */
enum class LogLevel : std::uint8_t { Info, Success, Warning, Error, Game };

/** @brief One line of console output with its level. */
struct LogLine {
    LogLevel level{LogLevel::Info};
    std::string text;
};

/** @brief A bounded log of console lines shown in the Console panel. */
class ConsoleLog final {
  public:
    /**
     * @brief Appends a line, dropping the oldest ones beyond the limit.
     * @param level Line level.
     * @param text Line text.
     */
    void add(LogLevel level, std::string text);
    /**
     * @brief Appends an Info line.
     * @param text Line text.
     */
    void info(std::string text);
    /**
     * @brief Appends a Success line.
     * @param text Line text.
     */
    void success(std::string text);
    /**
     * @brief Appends a Warning line.
     * @param text Line text.
     */
    void warning(std::string text);
    /**
     * @brief Appends an Error line.
     * @param text Line text.
     */
    void error(std::string text);
    /**
     * @brief Appends streamed output, emitting a line per newline and holding
     * back any trailing partial line; carriage returns are dropped.
     * @param level Level of the emitted lines.
     * @param chunk Next piece of output.
     */
    void append_stream(LogLevel level, std::string_view chunk);
    /** @brief Removes all lines. */
    void clear() noexcept;

    /** @brief Returns the lines, oldest first. */
    [[nodiscard]] const std::deque<LogLine>& lines() const noexcept;
    /** @brief Returns a counter that changes whenever the lines change. */
    [[nodiscard]] std::uint64_t revision() const noexcept;
    /** @brief Returns the number of Error lines currently held. */
    [[nodiscard]] std::size_t error_count() const noexcept;

  private:
    static constexpr std::size_t max_lines = 2000;

    std::deque<LogLine> lines_;
    std::string partial_;
    std::uint64_t revision_{};
    std::size_t error_count_{};
};

} // namespace voxel::editor
