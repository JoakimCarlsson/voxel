#include "assets/file_io.hpp"

#include <fstream>
#include <random>
#include <sstream>
#include <stdexcept>
#include <system_error>

namespace voxel {
namespace {

/**
 * @brief Produces a random hexadecimal string for temporary file names.
 * @return A hexadecimal suffix.
 */
[[nodiscard]] std::string unique_suffix() {
    static thread_local std::mt19937_64 generator{std::random_device{}()};
    std::uniform_int_distribution<std::uint64_t> distribution;
    std::ostringstream stream;
    stream << std::hex << distribution(generator);
    return stream.str();
}

/**
 * @brief Creates the parent directory of a path if it is missing.
 * @param path File whose parent directory must exist.
 * @throws std::runtime_error If the directory does not exist and cannot be
 * created.
 */
void create_parent(const std::filesystem::path& path) {
    const std::filesystem::path parent = path.parent_path();
    if (parent.empty()) {
        return;
    }
    std::error_code failed;
    std::filesystem::create_directories(parent, failed);
    if (failed && !std::filesystem::is_directory(parent)) {
        throw std::runtime_error{"could not create directory " +
                                 parent.string()};
    }
}

} // namespace

std::string read_text_file(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary};
    if (!file) {
        throw std::runtime_error{"could not open " + path.string()};
    }
    std::ostringstream stream;
    stream << file.rdbuf();
    if (!file && !file.eof()) {
        throw std::runtime_error{"could not read " + path.string()};
    }
    return stream.str();
}

std::vector<std::byte> read_file_bytes(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary | std::ios::ate};
    if (!file) {
        throw std::runtime_error{"could not open " + path.string()};
    }
    const std::streamoff size = file.tellg();
    if (size < 0) {
        throw std::runtime_error{"could not measure " + path.string()};
    }
    file.seekg(0, std::ios::beg);
    std::vector<std::byte> bytes(static_cast<std::size_t>(size));
    if (size > 0) {
        file.read(reinterpret_cast<char*>(bytes.data()),
                  static_cast<std::streamsize>(size));
        if (!file) {
            throw std::runtime_error{"could not read " + path.string()};
        }
    }
    return bytes;
}

void write_text_file(const std::filesystem::path& path, std::string_view text) {
    create_parent(path);
    std::ofstream file{path, std::ios::binary | std::ios::trunc};
    if (!file) {
        throw std::runtime_error{"could not open " + path.string() +
                                 " for writing"};
    }
    file.write(text.data(), static_cast<std::streamsize>(text.size()));
    file.flush();
    if (!file) {
        throw std::runtime_error{"could not write " + path.string()};
    }
}

void replace_text_file(const std::filesystem::path& path, std::string_view text,
                       const std::filesystem::path& backup_directory) {
    create_parent(path);
    const std::filesystem::path temporary =
        path.parent_path() /
        (path.filename().string() + "." + unique_suffix() + ".tmp");
    write_text_file(temporary, text);

    std::error_code failed;
    if (!backup_directory.empty() && std::filesystem::exists(path, failed)) {
        std::filesystem::create_directories(backup_directory, failed);
        const std::filesystem::path backup =
            backup_directory / (path.filename().string() + ".previous");
        std::filesystem::copy_file(
            path, backup, std::filesystem::copy_options::overwrite_existing,
            failed);
    }

    std::error_code renamed;
    std::filesystem::rename(temporary, path, renamed);
    if (!renamed) {
        return;
    }
    std::error_code removed;
    std::filesystem::remove(temporary, removed);
    throw std::runtime_error{"could not replace " + path.string() + ": " +
                             renamed.message()};
}

} // namespace voxel
