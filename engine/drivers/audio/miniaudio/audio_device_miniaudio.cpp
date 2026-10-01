#include "audio/audio_device.hpp"
#include "core/profiling.hpp"
#include "drivers/audio/miniaudio/miniaudio_include.hpp"

#include <cstring>
#include <utility>

namespace voxel::audio_driver {
namespace {

/** Playback device backed by miniaudio. */
class MiniaudioDevice final : public Device {
  public:
    /**
     * @brief Creates a closed device that renders through a callback.
     * @param callback Render callback.
     * @param user Value passed to the callback.
     */
    MiniaudioDevice(RenderCallback callback, void* user)
        : callback_{callback}, user_{user} {}

    /** Stops and releases the device when open. */
    ~MiniaudioDevice() override {
        if (started_) {
            ma_device_uninit(&device_);
        }
    }

    /**
     * @brief Opens and starts a stereo float playback device.
     * @param request Requested rate.
     * @param diagnostic Receives a message on failure.
     * @return True on success.
     */
    [[nodiscard]] bool open(const DeviceRequest& request,
                            std::string& diagnostic) {
        ma_device_config config =
            ma_device_config_init(ma_device_type_playback);
        config.playback.format = ma_format_f32;
        config.playback.channels = 2;
        config.sampleRate = request.sample_rate;
        config.dataCallback = &MiniaudioDevice::data_callback;
        config.pUserData = this;
        if (ma_device_init(nullptr, &config, &device_) != MA_SUCCESS) {
            diagnostic = "the audio device could not be initialised";
            return false;
        }
        started_ = true;
        name_ = device_.playback.name;
        rate_ = device_.sampleRate;
        if (ma_device_start(&device_) != MA_SUCCESS) {
            diagnostic = "the audio device could not be started";
            return false;
        }
        return true;
    }

    /**
     * @brief Reports the rate the device runs at.
     * @return Sample rate in hertz.
     */
    [[nodiscard]] std::uint32_t sample_rate() const noexcept override {
        return rate_;
    }

    /**
     * @brief Reports the device name.
     * @return Device name.
     */
    [[nodiscard]] const std::string& name() const noexcept override {
        return name_;
    }

  private:
    /**
     * @brief Audio thread entry that names the thread, opens a profile zone and
     * calls the render callback.
     * @param device Device whose user data is the owning MiniaudioDevice.
     * @param output Interleaved stereo float buffer to fill.
     * @param frames Frames to render.
     */
    static void data_callback(ma_device* device, void* output, const void*,
                              ma_uint32 frames) {
        auto* self = static_cast<MiniaudioDevice*>(device->pUserData);
        if (self == nullptr || self->callback_ == nullptr) {
            return;
        }
        thread_local const bool named = [] {
            profile_thread_name("audio");
            return true;
        }();
        static_cast<void>(named);
        VOXEL_PROFILE_ZONE("audio callback");
        self->callback_(self->user_, static_cast<float*>(output), frames);
    }

    ma_device device_;
    RenderCallback callback_{};
    void* user_{};
    std::string name_;
    std::uint32_t rate_{};
    bool started_{};
};

} // namespace

bool device_available() noexcept {
    return true;
}

std::unique_ptr<Device> open_device(const DeviceRequest& request,
                                    std::string& diagnostic) {
    auto device =
        std::make_unique<MiniaudioDevice>(request.callback, request.user);
    if (!device->open(request, diagnostic)) {
        return nullptr;
    }
    return device;
}

} // namespace voxel::audio_driver
