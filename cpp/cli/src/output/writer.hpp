#pragma once

#include "output/result.hpp"

#include <cstdint>
#include <string>
#include <string_view>

namespace voxel::cli {

/** @brief The output formats the command can write. */
enum class Format : std::uint8_t { Human, Json, Ndjson, Tsv };

/**
 * @brief Returns the name of a format as accepted by --format.
 * @param format The format.
 */
[[nodiscard]] std::string_view format_key(Format format) noexcept;
/**
 * @brief Looks up a format by name.
 * @param key The format name.
 * @param format Receives the format when the name is known.
 * @return False when the name is not a format.
 */
[[nodiscard]] bool format_from_key(std::string_view key,
                                   Format& format) noexcept;

/**
 * @brief Renders a result for standard output.
 * @param result The result to render.
 * @param format The output format.
 * @param color Whether human output may use terminal colors.
 * @return The text, empty when the result has nothing to show.
 */
[[nodiscard]] std::string render(const OpResult& result, Format format,
                                 bool color = false);
/**
 * @brief Renders a failure for standard error.
 * @param failure The failure to render.
 * @param format The output format.
 * @param color Whether human output may use terminal colors.
 * @return The text, ending in a newline.
 */
[[nodiscard]] std::string render_failure(const Failure& failure, Format format,
                                         bool color = false);
/**
 * @brief Renders one progress event.
 * @param event The event.
 * @param format The output format.
 * @return The event as JSON, or its message line; empty when it has no message
 * in text formats.
 */
[[nodiscard]] std::string render_event(const Value& event, Format format);

} // namespace voxel::cli
