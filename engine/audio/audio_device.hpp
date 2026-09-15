#pragma once

#include <cstdint>
#include <memory>
#include <string>

namespace voxel::audio_driver {

using RenderCallback = void (*)(void* user, float* interleaved_stereo,
                                std::uint32_t frames);

struct DeviceRequest {
    std::uint32_t sample_rate{48000};
    std::string name;
    RenderCallback callback{};
    void* user{};
};

class Device {
  public:
    Device() = default;
    virtual ~Device() = default;

    Device(const Device&) = delete;
    Device& operator=(const Device&) = delete;

    [[nodiscard]] virtual std::uint32_t sample_rate() const noexcept = 0;
    [[nodiscard]] virtual const std::string& name() const noexcept = 0;
};

[[nodiscard]] bool device_available() noexcept;
[[nodiscard]] std::unique_ptr<Device> open_device(const DeviceRequest& request,
                                                  std::string& diagnostic);

} // namespace voxel::audio_driver
