#include "audio/audio_decode.hpp"

#include <stdexcept>
#include <string>

namespace voxel::audio_driver {

bool can_decode(AudioFormat) noexcept {
    return false;
}

std::unique_ptr<AudioStream> open_stream(const std::filesystem::path&,
                                         AudioFormat) {
    return nullptr;
}

AudioClip decode(std::span<const std::byte>, AudioFormat format) {
    throw std::runtime_error{"this build decodes no " +
                             std::string{audio_format_key(format)} +
                             " audio: configure VOXEL_ENABLE_AUDIO=ON"};
}

} // namespace voxel::audio_driver
