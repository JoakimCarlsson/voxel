#pragma once

#include <cstdint>
#include <memory>
#include <string>

namespace voxel::audio_driver {

/** Callback that fills interleaved stereo float frames; runs on the audio
 * thread. */
using RenderCallback = void (*)(void* user, float* interleaved_stereo,
                                std::uint32_t frames);

/** Parameters for opening an output device. */
struct DeviceRequest {
    std::uint32_t sample_rate{48000};
    std::string name;
    RenderCallback callback{};
    void* user{};
};

/** An open audio output device. */
class Device {
  public:
    /** Creates an empty device. */
    Device() = default;
    /** Destroys the device and stops playback. */
    virtual ~Device() = default;

    /** Devices are not copyable. */
    Device(const Device&) = delete;
    /** Devices are not copy-assignable. */
    Device& operator=(const Device&) = delete;

    /**
     * @brief Reports the rate the device runs at.
     * @return Sample rate in hertz.
     */
    [[nodiscard]] virtual std::uint32_t sample_rate() const noexcept = 0;
    /**
     * @brief Reports the device name.
     * @return Device name.
     */
    [[nodiscard]] virtual const std::string& name() const noexcept = 0;
};

/**
 * @brief Tells whether this build has an audio device backend.
 * @return True when a device can be opened.
 */
[[nodiscard]] bool device_available() noexcept;
/**
 * @brief Opens and starts an output device.
 * @param request Rate, callback and user data.
 * @param diagnostic Receives a message on failure.
 * @return The device, or null on failure.
 */
[[nodiscard]] std::unique_ptr<Device> open_device(const DeviceRequest& request,
                                                  std::string& diagnostic);

} // namespace voxel::audio_driver
