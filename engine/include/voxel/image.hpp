#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace voxel {

struct Image {
    std::uint32_t width{};
    std::uint32_t height{};
    std::vector<std::uint8_t> pixels;

    [[nodiscard]] bool empty() const noexcept {
        return width == 0 || height == 0 || pixels.empty();
    }
    [[nodiscard]] std::size_t expected_bytes() const noexcept {
        return static_cast<std::size_t>(width) * height * 4;
    }
};

[[nodiscard]] std::string write_png(const Image& image);
void save_png(const Image& image, const std::filesystem::path& path);

} // namespace voxel
