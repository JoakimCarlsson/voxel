#include "audio/audio_bridge.hpp"
#include "audio/audio_device.hpp"
#include "core/profiling.hpp"

#include <algorithm>
#include <string>

namespace voxel::audio_driver {
namespace {

constexpr std::size_t message_capacity = 256;

/** Playback device opened by the Rust audio device crate. */
class RustDevice final : public Device {
  public:
    /**
     * @brief Creates a closed device that renders through a callback.
     * @param callback Render callback.
     * @param user Value passed to the callback.
     */
    RustDevice(RenderCallback callback, void* user)
        : callback_{callback}, user_{user} {}

    /** Stops the device, which joins its audio thread, when open. */
    ~RustDevice() override {
        if (token_ != 0) {
            voxel_audio_device_close(token_);
        }
    }

    /**
     * @brief Opens and starts a stereo float playback device.
     * @param request Requested rate and device name.
     * @param diagnostic Receives a message on failure.
     * @return True on success.
     */
    [[nodiscard]] bool open(const DeviceRequest& request,
                            std::string& diagnostic) {
        std::string problem(message_capacity, '\0');
        VoxelAudioBuffer message{
            reinterpret_cast<std::uint8_t*>(problem.data()), problem.size(), 0};
        name_.assign(message_capacity, '\0');
        VoxelAudioBuffer name{reinterpret_cast<std::uint8_t*>(name_.data()),
                              name_.size(), 0};
        token_ = voxel_audio_device_open(
            reinterpret_cast<const std::uint8_t*>(request.name.data()),
            request.name.size(), request.sample_rate,
            &RustDevice::data_callback, this, &rate_, &name, &message);
        if (token_ == 0) {
            problem.resize(std::min(message.length, problem.size()));
            diagnostic = "the audio device could not be opened: " + problem;
            return false;
        }
        name_.resize(std::min(name.length, name_.size()));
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
     * @param user The owning RustDevice.
     * @param output Interleaved stereo float buffer to fill.
     * @param frames Frames to render.
     */
    static void data_callback(void* user, float* output, std::uint32_t frames) {
        auto* self = static_cast<RustDevice*>(user);
        if (self == nullptr || self->callback_ == nullptr) {
            return;
        }
        thread_local const bool named = [] {
            profile_thread_name("audio");
            return true;
        }();
        static_cast<void>(named);
        VOXEL_PROFILE_ZONE("audio callback");
        self->callback_(self->user_, output, frames);
    }

    RenderCallback callback_{};
    void* user_{};
    std::string name_;
    std::uint32_t rate_{};
    std::uint64_t token_{};
};

} // namespace

bool device_available() noexcept {
    return true;
}

std::unique_ptr<Device> open_device(const DeviceRequest& request,
                                    std::string& diagnostic) {
    auto device = std::make_unique<RustDevice>(request.callback, request.user);
    if (!device->open(request, diagnostic)) {
        return nullptr;
    }
    return device;
}

} // namespace voxel::audio_driver
