#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace voxel {

/** @brief An RGBA8 image. */
struct Image {
    std::uint32_t width{};
    std::uint32_t height{};
    std::vector<std::uint8_t> pixels;

    /**
     * @brief Tells whether the image has no usable pixels.
     * @return True when empty.
     */
    [[nodiscard]] bool empty() const noexcept {
        return width == 0 || height == 0 || pixels.empty();
    }
    /**
     * @brief Returns the pixel byte count the dimensions require.
     * @return Width times height times four.
     */
    [[nodiscard]] std::size_t expected_bytes() const noexcept {
        return static_cast<std::size_t>(width) * height * 4;
    }
};

/**
 * @brief Encodes an image as PNG.
 * @param image Image to encode.
 * @return PNG file bytes.
 */
[[nodiscard]] std::string write_png(const Image& image);
/**
 * @brief Writes an image as a PNG file.
 * @param image Image to write.
 * @param path Destination path.
 */
void save_png(const Image& image, const std::filesystem::path& path);

} // namespace voxel
