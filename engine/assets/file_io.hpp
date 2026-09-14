#pragma once

#include <filesystem>
#include <string>
#include <string_view>

namespace voxel {

[[nodiscard]] std::string read_text_file(const std::filesystem::path& path);
void write_text_file(const std::filesystem::path& path, std::string_view text);
void replace_text_file(const std::filesystem::path& path, std::string_view text,
                       const std::filesystem::path& backup_directory);

} // namespace voxel
