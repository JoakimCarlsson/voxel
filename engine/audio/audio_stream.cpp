#include "audio/audio_stream.hpp"

#include "audio/audio_decode.hpp"

#include <algorithm>
#include <array>
#include <cstring>
#include <fstream>
#include <stdexcept>
#include <string>

namespace voxel {
namespace {

/**
 * @brief Reads a little-endian 32-bit value.
 * @param bytes Four bytes.
 * @return The value.
 */
[[nodiscard]] std::uint32_t read_u32(const std::array<std::byte, 4>& bytes) {
    std::uint32_t value = 0;
    for (std::size_t index = 0; index < 4; ++index) {
        value |=
            static_cast<std::uint32_t>(static_cast<unsigned char>(bytes[index]))
            << (8u * index);
    }
    return value;
}

/**
 * Streams a PCM or IEEE float WAV file from disk.
 */
class WavStream final : public AudioStream {
  public:
    /**
     * @brief Opens and parses a WAV file.
     * @param path File to open.
     * @throws std::runtime_error When the file cannot be opened or is not a
     * usable WAV.
     */
    explicit WavStream(const std::filesystem::path& path)
        : file_{path, std::ios::binary} {
        if (!file_) {
            throw std::runtime_error{"could not open " + path.string()};
        }
        parse(path);
    }

    /**
     * @brief Format of the file.
     * @return The stream info.
     */
    [[nodiscard]] const AudioClipInfo& info() const noexcept override {
        return info_;
    }

    /**
     * @brief Decodes the next frames to float.
     * @param interleaved Output buffer.
     * @return Frames decoded; 0 at the end.
     */
    [[nodiscard]] std::size_t read(std::span<float> interleaved) override {
        const std::size_t wanted = interleaved.size() / info_.channels;
        const auto remaining =
            static_cast<std::size_t>(info_.frames.value - cursor_);
        const std::size_t count = std::min(wanted, remaining);
        if (count == 0) {
            return 0;
        }
        scratch_.resize(count * info_.channels * stride_);
        file_.read(reinterpret_cast<char*>(scratch_.data()),
                   static_cast<std::streamsize>(scratch_.size()));
        const auto read_bytes = static_cast<std::size_t>(file_.gcount());
        const std::size_t samples = read_bytes / stride_;
        for (std::size_t index = 0; index < samples; ++index) {
            interleaved[index] = decode(index * stride_);
        }
        cursor_ += static_cast<std::int64_t>(samples / info_.channels);
        return samples / info_.channels;
    }

    /**
     * @brief Moves the read position, clamped to the file.
     * @param frame Target frame.
     */
    void seek(std::int64_t frame) override {
        const std::int64_t wanted =
            std::clamp<std::int64_t>(frame, 0, info_.frames.value);
        file_.clear();
        file_.seekg(static_cast<std::streamoff>(
                        data_offset_ + (static_cast<std::size_t>(wanted) *
                                        info_.channels * stride_)),
                    std::ios::beg);
        cursor_ = wanted;
    }

  private:
    /**
     * @brief Reads the RIFF chunks, fills the stream info and seeks to the
     * start.
     * @param path File path used in error messages.
     * @throws std::runtime_error When the header is missing, incomplete or of
     * an unsupported format.
     */
    void parse(const std::filesystem::path& path) {
        std::array<std::byte, 4> tag{};
        std::array<std::byte, 4> size_bytes{};
        const auto read_tag = [this, &tag] {
            file_.read(reinterpret_cast<char*>(tag.data()), 4);
            return static_cast<bool>(file_);
        };
        const auto read_size = [this, &size_bytes] {
            file_.read(reinterpret_cast<char*>(size_bytes.data()), 4);
            return read_u32(size_bytes);
        };
        const auto matches = [&tag](const char* wanted) {
            for (std::size_t index = 0; index < 4; ++index) {
                if (static_cast<char>(tag[index]) != wanted[index]) {
                    return false;
                }
            }
            return true;
        };

        if (!read_tag() || !matches("RIFF")) {
            throw std::runtime_error{path.string() + " is not a RIFF stream"};
        }
        static_cast<void>(read_size());
        if (!read_tag() || !matches("WAVE")) {
            throw std::runtime_error{path.string() + " is not a WAVE stream"};
        }
        std::uint16_t format_tag = 0;
        std::uint32_t data_size = 0;
        while (read_tag()) {
            const std::uint32_t chunk = read_size();
            if (matches("fmt ")) {
                std::vector<std::byte> body(chunk);
                file_.read(reinterpret_cast<char*>(body.data()),
                           static_cast<std::streamsize>(chunk));
                const auto at = [&body](std::size_t offset) {
                    return static_cast<std::uint16_t>(
                        static_cast<unsigned char>(body[offset]) |
                        (static_cast<unsigned char>(body[offset + 1]) << 8u));
                };
                format_tag = at(0);
                info_.channels = at(2);
                info_.sample_rate = static_cast<std::uint32_t>(at(4)) |
                                    (static_cast<std::uint32_t>(at(6)) << 16u);
                bits_ = at(14);
                if (format_tag == 0xFFFE && chunk >= 40) {
                    format_tag = at(24);
                }
            } else if (matches("data")) {
                data_offset_ = static_cast<std::size_t>(file_.tellg());
                data_size = chunk;
                file_.seekg(chunk + (chunk % 2), std::ios::cur);
            } else {
                file_.seekg(chunk + (chunk % 2), std::ios::cur);
            }
        }
        if (info_.channels == 0 || info_.sample_rate == 0 || bits_ == 0 ||
            data_size == 0) {
            throw std::runtime_error{path.string() +
                                     " has no usable fmt/data pair"};
        }
        if (format_tag != 1 && format_tag != 3) {
            throw std::runtime_error{
                path.string() + ": only PCM and IEEE float WAV are supported"};
        }
        floating_ = format_tag == 3;
        stride_ = bits_ / 8u;
        info_.format = AudioFormat::Wav;
        info_.policy = AudioStreamPolicy::Automatic;
        info_.frames = AudioFrames{
            static_cast<std::int64_t>(data_size / stride_ / info_.channels)};
        seek(0);
    }

    /**
     * @brief Converts one sample in the scratch buffer to float.
     * @param offset Byte offset of the sample.
     * @return The sample in [-1, 1].
     */
    [[nodiscard]] float decode(std::size_t offset) const {
        if (floating_) {
            float value = 0.0F;
            std::memcpy(&value, scratch_.data() + offset, sizeof(value));
            return value;
        }
        switch (bits_) {
        case 8:
            return (static_cast<float>(
                        static_cast<unsigned char>(scratch_[offset])) -
                    128.0F) /
                   128.0F;
        case 16: {
            const auto value = static_cast<std::int16_t>(
                static_cast<unsigned char>(scratch_[offset]) |
                (static_cast<unsigned char>(scratch_[offset + 1]) << 8u));
            return static_cast<float>(value) / 32768.0F;
        }
        case 24: {
            std::int32_t value =
                static_cast<std::int32_t>(
                    static_cast<unsigned char>(scratch_[offset])) |
                (static_cast<std::int32_t>(
                     static_cast<unsigned char>(scratch_[offset + 1]))
                 << 8) |
                (static_cast<std::int32_t>(
                     static_cast<unsigned char>(scratch_[offset + 2]))
                 << 16);
            if ((value & 0x00800000) != 0) {
                value |= static_cast<std::int32_t>(0xFF000000u);
            }
            return static_cast<float>(value) / 8388608.0F;
        }
        default:
            break;
        }
        std::int32_t value = 0;
        std::memcpy(&value, scratch_.data() + offset, sizeof(value));
        return static_cast<float>(value) / 2147483648.0F;
    }

    std::ifstream file_;
    AudioClipInfo info_{};
    std::vector<std::byte> scratch_;
    std::size_t data_offset_{};
    std::size_t stride_{2};
    std::uint16_t bits_{16};
    bool floating_{};
    std::int64_t cursor_{};
};

} // namespace

std::unique_ptr<AudioStream>
open_audio_stream(const std::filesystem::path& path) {
    const AudioFormat format = audio_format_of(path);
    if (format == AudioFormat::Unknown) {
        throw std::runtime_error{"unsupported audio file " +
                                 path.generic_string()};
    }
    if (format == AudioFormat::Wav) {
        return std::make_unique<WavStream>(path);
    }
    std::unique_ptr<AudioStream> opened =
        audio_driver::open_stream(path, format);
    if (opened == nullptr) {
        throw std::runtime_error{
            "this build cannot stream " +
            std::string{audio_format_key(format)} +
            ": configure the engine with VOXEL_ENABLE_AUDIO=ON"};
    }
    return opened;
}

void StreamRing::configure(const StreamShape& shape) {
    channels_ = shape.channels == 0 ? 1 : shape.channels;
    capacity_ = shape.frames + 1;
    data_.assign(capacity_ * channels_, 0.0F);
    reset();
}

void StreamRing::reset() noexcept {
    head_.store(0, std::memory_order_relaxed);
    tail_.store(0, std::memory_order_relaxed);
    exhausted_.store(false, std::memory_order_release);
}

std::size_t StreamRing::writable_frames() const noexcept {
    if (capacity_ == 0) {
        return 0;
    }
    const std::size_t head = head_.load(std::memory_order_relaxed);
    const std::size_t tail = tail_.load(std::memory_order_acquire);
    return capacity_ - 1 - ((head + capacity_ - tail) % capacity_);
}

std::size_t StreamRing::readable_frames() const noexcept {
    if (capacity_ == 0) {
        return 0;
    }
    const std::size_t head = head_.load(std::memory_order_acquire);
    const std::size_t tail = tail_.load(std::memory_order_relaxed);
    return (head + capacity_ - tail) % capacity_;
}

void StreamRing::write(std::span<const float> interleaved) noexcept {
    if (capacity_ == 0) {
        return;
    }
    std::size_t head = head_.load(std::memory_order_relaxed);
    const std::size_t frames = interleaved.size() / channels_;
    for (std::size_t frame = 0; frame < frames; ++frame) {
        for (std::uint32_t channel = 0; channel < channels_; ++channel) {
            data_[(head * channels_) + channel] =
                interleaved[(frame * channels_) + channel];
        }
        head = (head + 1) % capacity_;
    }
    head_.store(head, std::memory_order_release);
}

bool StreamRing::read_frame(StereoSample& out) noexcept {
    if (capacity_ == 0) {
        return false;
    }
    const std::size_t tail = tail_.load(std::memory_order_relaxed);
    if (tail == head_.load(std::memory_order_acquire)) {
        return false;
    }
    const std::size_t base = tail * channels_;
    out.left = data_[base];
    out.right = channels_ > 1 ? data_[base + 1] : data_[base];
    tail_.store((tail + 1) % capacity_, std::memory_order_release);
    return true;
}

} // namespace voxel
