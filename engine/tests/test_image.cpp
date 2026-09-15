#include "tests/check.hpp"

#include <chrono>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <system_error>
#include <voxel/image.hpp>

namespace voxel::test {
namespace {

struct Size {
    std::uint32_t width{};
    std::uint32_t height{};
};

[[nodiscard]] Image checkerboard(Size size) {
    const std::uint32_t width = size.width;
    const std::uint32_t height = size.height;
    Image image;
    image.width = width;
    image.height = height;
    image.pixels.resize(image.expected_bytes());
    for (std::uint32_t y = 0; y < height; ++y) {
        for (std::uint32_t x = 0; x < width; ++x) {
            const std::size_t at =
                (static_cast<std::size_t>(y) * width + x) * 4;
            const bool light = ((x / 4) + (y / 4)) % 2 == 0;
            image.pixels[at] = light ? 220 : 30;
            image.pixels[at + 1] = static_cast<std::uint8_t>(x);
            image.pixels[at + 2] = static_cast<std::uint8_t>(y);
            image.pixels[at + 3] = 255;
        }
    }
    return image;
}

[[nodiscard]] std::uint32_t be32(std::string_view bytes, std::size_t at) {
    return (static_cast<std::uint32_t>(static_cast<std::uint8_t>(bytes[at]))
            << 24) |
           (static_cast<std::uint32_t>(static_cast<std::uint8_t>(bytes[at + 1]))
            << 16) |
           (static_cast<std::uint32_t>(static_cast<std::uint8_t>(bytes[at + 2]))
            << 8) |
           static_cast<std::uint32_t>(static_cast<std::uint8_t>(bytes[at + 3]));
}

[[nodiscard]] bool chunks_are_sound(std::string_view bytes, std::string& first,
                                    std::string& last, std::size_t& count) {
    std::size_t at = 8;
    count = 0;
    while (at + 12 <= bytes.size()) {
        const std::uint32_t length = be32(bytes, at);
        if (at + 12 + length > bytes.size()) {
            return false;
        }
        const std::string name{bytes.substr(at + 4, 4)};
        if (count == 0) {
            first = name;
        }
        last = name;
        ++count;
        at += 12 + length;
    }
    return at == bytes.size();
}

} // namespace

void test_image() {
    const Image image = checkerboard(Size{24, 12});
    const std::string bytes = write_png(image);

    const std::string signature{"\x89PNG\r\n\x1a\n", 8};
    VOXEL_CHECK(bytes.size() > 8);
    VOXEL_CHECK(bytes.compare(0, 8, signature) == 0);

    std::string first;
    std::string last;
    std::size_t count = 0;
    VOXEL_CHECK(chunks_are_sound(bytes, first, last, count));
    VOXEL_CHECK(first == "IHDR");
    VOXEL_CHECK(last == "IEND");
    VOXEL_CHECK(count == 3);
    VOXEL_CHECK(be32(bytes, 16) == 24);
    VOXEL_CHECK(be32(bytes, 20) == 12);
    VOXEL_CHECK(static_cast<std::uint8_t>(bytes[24]) == 8);
    VOXEL_CHECK(static_cast<std::uint8_t>(bytes[25]) == 6);

    bool threw = false;
    try {
        static_cast<void>(write_png(Image{}));
    } catch (const std::invalid_argument&) {
        threw = true;
    }
    VOXEL_CHECK(threw);

    threw = false;
    try {
        Image short_one;
        short_one.width = 8;
        short_one.height = 8;
        short_one.pixels.assign(16, 0);
        static_cast<void>(write_png(short_one));
    } catch (const std::invalid_argument&) {
        threw = true;
    }
    VOXEL_CHECK(threw);

    std::error_code failure;
    const auto stamp =
        std::chrono::steady_clock::now().time_since_epoch().count();
    const std::filesystem::path path =
        std::filesystem::temp_directory_path(failure) /
        ("voxel-image-" + std::to_string(stamp) + ".png");
    save_png(image, path);
    std::ifstream stream{path, std::ios::binary};
    VOXEL_CHECK(stream.good());
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    stream.close();
    VOXEL_CHECK(buffer.str() == bytes);
    std::filesystem::remove(path, failure);
}

} // namespace voxel::test
