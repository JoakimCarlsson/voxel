#include "assets/file_io.hpp"

#include "assets/document_bridge.hpp"

#include <fstream>
#include <sstream>
#include <stdexcept>

namespace voxel {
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
    ByteWriter request;
    request.string(path_text(path));
    request.string(text);
    static_cast<void>(document_call(DocumentOp::WriteFile, request));
}

void replace_text_file(const std::filesystem::path& path, std::string_view text,
                       const std::filesystem::path& backup_directory) {
    ByteWriter request;
    request.string(path_text(path));
    request.string(text);
    request.string(path_text(backup_directory));
    static_cast<void>(document_call(DocumentOp::ReplaceFile, request));
}

} // namespace voxel
