#include "assets/file_io.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <stdexcept>
#include <string>
#include <string_view>
#include <voxel/image.hpp>

namespace voxel {
namespace {

/** Largest payload of one stored deflate block. */
constexpr std::size_t stored_block_limit = 65535;
/** Modulus of the Adler-32 checksum. */
constexpr std::uint32_t adler_modulus = 65521;

/**
 * @brief Appends a 32-bit value in big-endian order.
 * @param out Output bytes.
 * @param value Value to append.
 */
void push_be32(std::string& out, std::uint32_t value) {
    out.push_back(static_cast<char>((value >> 24) & 0xFF));
    out.push_back(static_cast<char>((value >> 16) & 0xFF));
    out.push_back(static_cast<char>((value >> 8) & 0xFF));
    out.push_back(static_cast<char>(value & 0xFF));
}

/**
 * @brief Returns the lazily built CRC-32 lookup table.
 * @return The 256-entry table.
 */
[[nodiscard]] const std::array<std::uint32_t, 256>& crc_table() {
    static const std::array<std::uint32_t, 256> table = [] {
        std::array<std::uint32_t, 256> values{};
        for (std::uint32_t index = 0; index < values.size(); ++index) {
            std::uint32_t value = index;
            for (int bit = 0; bit < 8; ++bit) {
                value = (value & 1U) != 0U ? 0xEDB88320U ^ (value >> 1)
                                           : value >> 1;
            }
            values[index] = value;
        }
        return values;
    }();
    return table;
}

/**
 * @brief Computes the CRC-32 of bytes.
 * @param bytes Input bytes.
 * @return The checksum.
 */
[[nodiscard]] std::uint32_t crc32_of(std::string_view bytes) {
    std::uint32_t value = 0xFFFFFFFFU;
    for (const char character : bytes) {
        const auto byte = static_cast<std::uint8_t>(character);
        value = crc_table()[(value ^ byte) & 0xFFU] ^ (value >> 8);
    }
    return value ^ 0xFFFFFFFFU;
}

/**
 * @brief Computes the Adler-32 checksum of bytes.
 * @param bytes Input bytes.
 * @return The checksum.
 */
[[nodiscard]] std::uint32_t adler32_of(std::string_view bytes) {
    std::uint32_t low = 1;
    std::uint32_t high = 0;
    for (const char character : bytes) {
        low = (low + static_cast<std::uint8_t>(character)) % adler_modulus;
        high = (high + low) % adler_modulus;
    }
    return (high << 16) | low;
}

/**
 * @brief Appends a PNG chunk with its length and CRC.
 * @param out Output bytes.
 * @param name Four-character chunk type.
 * @param content Chunk payload.
 */
void push_chunk(std::string& out, const char (&name)[5],
                std::string_view content) {
    push_be32(out, static_cast<std::uint32_t>(content.size()));
    const std::size_t start = out.size();
    out.append(name, 4);
    out.append(content);
    push_be32(out, crc32_of(std::string_view{out}.substr(start)));
}

/**
 * @brief Wraps bytes in a zlib stream of uncompressed deflate blocks.
 * @param raw Bytes to wrap.
 * @return The zlib stream with its Adler-32 trailer.
 */
[[nodiscard]] std::string deflate_stored(std::string_view raw) {
    std::string out;
    out.push_back(static_cast<char>(0x78));
    out.push_back(static_cast<char>(0x01));
    std::size_t at = 0;
    do {
        const std::size_t size = std::min(stored_block_limit, raw.size() - at);
        const bool last = at + size >= raw.size();
        out.push_back(static_cast<char>(last ? 1 : 0));
        out.push_back(static_cast<char>(size & 0xFF));
        out.push_back(static_cast<char>((size >> 8) & 0xFF));
        const std::uint16_t inverted = static_cast<std::uint16_t>(~size);
        out.push_back(static_cast<char>(inverted & 0xFF));
        out.push_back(static_cast<char>((inverted >> 8) & 0xFF));
        out.append(raw.substr(at, size));
        at += size;
    } while (at < raw.size());
    push_be32(out, adler32_of(raw));
    return out;
}

} // namespace

std::string write_png(const Image& image) {
    if (image.empty()) {
        throw std::invalid_argument{"an image needs a size and pixels"};
    }
    if (image.pixels.size() < image.expected_bytes()) {
        throw std::invalid_argument{
            "the image has fewer pixels than its size says"};
    }

    std::string raw;
    raw.reserve(image.expected_bytes() + image.height);
    const std::size_t stride = static_cast<std::size_t>(image.width) * 4;
    for (std::uint32_t row = 0; row < image.height; ++row) {
        raw.push_back(0);
        const char* line = reinterpret_cast<const char*>(image.pixels.data()) +
                           (static_cast<std::size_t>(row) * stride);
        raw.append(line, stride);
    }

    std::string header;
    push_be32(header, image.width);
    push_be32(header, image.height);
    header.push_back(8);
    header.push_back(6);
    header.push_back(0);
    header.push_back(0);
    header.push_back(0);

    std::string out;
    const std::array<std::uint8_t, 8> signature{137, 80, 78, 71,
                                                13,  10, 26, 10};
    for (const std::uint8_t byte : signature) {
        out.push_back(static_cast<char>(byte));
    }
    push_chunk(out, "IHDR", header);
    push_chunk(out, "IDAT", deflate_stored(raw));
    push_chunk(out, "IEND", {});
    return out;
}

void save_png(const Image& image, const std::filesystem::path& path) {
    const std::string bytes = write_png(image);
    write_text_file(path, bytes);
}

} // namespace voxel
