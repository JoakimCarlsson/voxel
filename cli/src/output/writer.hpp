#pragma once

#include "output/result.hpp"

#include <cstdint>
#include <string>
#include <string_view>

namespace voxel::cli {

enum class Format : std::uint8_t { Human, Json, Ndjson, Tsv };

[[nodiscard]] std::string_view format_key(Format format) noexcept;
[[nodiscard]] bool format_from_key(std::string_view key,
                                   Format& format) noexcept;

[[nodiscard]] std::string render(const OpResult& result, Format format,
                                 bool color = false);
[[nodiscard]] std::string render_failure(const Failure& failure, Format format,
                                         bool color = false);
[[nodiscard]] std::string render_event(const Value& event, Format format);

} // namespace voxel::cli
