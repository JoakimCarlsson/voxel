#include "assets/asset_bridge.hpp"
#include "assets/file_io.hpp"

#include <algorithm>
#include <stdexcept>
#include <string>
#include <voxel/image.hpp>

namespace voxel {
namespace {

/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 256;
/** Extra bytes the first output buffer holds beyond the pixels. */
constexpr std::size_t initial_overhead = 1024;

} // namespace

std::string write_png(const Image& image) {
    std::string out(image.pixels.size() + initial_overhead, '\0');
    std::string message(message_capacity, '\0');
    VoxelAssetBuffer output{reinterpret_cast<std::uint8_t*>(out.data()),
                            out.size(), 0};
    VoxelAssetBuffer error{reinterpret_cast<std::uint8_t*>(message.data()),
                           message.size(), 0};
    std::int32_t status =
        voxel_png_encode(image.width, image.height, image.pixels.data(),
                         image.pixels.size(), &output, &error);
    if (status == voxel_asset_buffer_too_small) {
        out.assign(output.length, '\0');
        output = VoxelAssetBuffer{reinterpret_cast<std::uint8_t*>(out.data()),
                                  out.size(), 0};
        status =
            voxel_png_encode(image.width, image.height, image.pixels.data(),
                             image.pixels.size(), &output, &error);
    }
    if (status == voxel_asset_ok) {
        out.resize(output.length);
        return out;
    }
    message.resize(std::min(error.length, message.size()));
    if (status == voxel_asset_invalid_argument) {
        throw std::invalid_argument{message};
    }
    throw std::runtime_error{message};
}

void save_png(const Image& image, const std::filesystem::path& path) {
    const std::string bytes = write_png(image);
    write_text_file(path, bytes);
}

} // namespace voxel
