#pragma once

#include <cstddef>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace voxel {

/**
 * @brief Reads a whole file as bytes into a string.
 * @param path File to read.
 * @return The file contents.
 * @throws std::runtime_error If the file cannot be opened or read.
 */
[[nodiscard]] std::string read_text_file(const std::filesystem::path& path);
/**
 * @brief Reads a whole file into a byte vector.
 * @param path File to read.
 * @return The file contents.
 * @throws std::runtime_error If the file cannot be opened, measured or read.
 */
[[nodiscard]] std::vector<std::byte>
read_file_bytes(const std::filesystem::path& path);
/**
 * @brief Writes text to a file, creating parent directories and truncating any
 * existing file.
 * @param path Destination file.
 * @param text Bytes to write.
 * @throws std::runtime_error If the directory cannot be created or the write
 * fails.
 */
void write_text_file(const std::filesystem::path& path, std::string_view text);
/**
 * @brief Replaces a file atomically by writing a temporary sibling and renaming
 * it over the target.
 * @param path File to replace.
 * @param text New contents.
 * @param backup_directory Where to copy the previous file as `<name>.previous`;
 * empty disables the backup.
 * @throws std::runtime_error If the write or the rename fails; the temporary
 * file is removed on rename failure.
 */
void replace_text_file(const std::filesystem::path& path, std::string_view text,
                       const std::filesystem::path& backup_directory);

} // namespace voxel
