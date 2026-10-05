#include "audio/audio_device.hpp"

namespace voxel::audio_driver {

bool device_available() noexcept {
    return false;
}

std::unique_ptr<Device> open_device(const DeviceRequest&,
                                    std::string& diagnostic) {
    diagnostic = "this build has no audio device backend";
    return nullptr;
}

} // namespace voxel::audio_driver
