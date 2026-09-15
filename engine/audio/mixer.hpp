#pragma once

#include <atomic>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_zone.hpp>

namespace voxel {

struct VoiceParameters {
    float gain_left{1.0F};
    float gain_right{1.0F};
    float rate{1.0F};
    float low_pass{1.0F};
    float reverb_send{};
    bool spatial{true};
};

enum class MixerCommandKind : std::uint8_t {
    Start,
    Update,
    Pause,
    Resume,
    Stop,
    StopAll,
    Bus,
    Reverb,
    Master,
    Suspend,
};

struct MixerCommand {
    MixerCommandKind kind{MixerCommandKind::Update};
    std::uint32_t voice{};
    std::uint32_t generation{};
    std::uint32_t bus{};
    const AudioClip* clip{};
    bool looping{};
    bool flag{};
    std::int64_t start_frame{};
    std::int64_t offset{};
    VoiceParameters parameters{};
    AudioBusSettings bus_settings{};
    AudioReverb reverb{};
    float master_gain{1.0F};
};

enum class MixerEventKind : std::uint8_t { Finished, Released };

struct MixerEvent {
    MixerEventKind kind{MixerEventKind::Finished};
    std::uint32_t voice{};
    std::uint32_t generation{};
    const AudioClip* clip{};
    std::int64_t position{};
};

template <class T> class MixerRing final {
  public:
    explicit MixerRing(std::size_t capacity)
        : slots_(capacity < 2 ? 2 : capacity) {}

    [[nodiscard]] bool push(const T& value) noexcept {
        const std::size_t head = head_.load(std::memory_order_relaxed);
        const std::size_t next = (head + 1) % slots_.size();
        if (next == tail_.load(std::memory_order_acquire)) {
            return false;
        }
        slots_[head] = value;
        head_.store(next, std::memory_order_release);
        return true;
    }

    [[nodiscard]] bool pop(T& value) noexcept {
        const std::size_t tail = tail_.load(std::memory_order_relaxed);
        if (tail == head_.load(std::memory_order_acquire)) {
            return false;
        }
        value = slots_[tail];
        tail_.store((tail + 1) % slots_.size(), std::memory_order_release);
        return true;
    }

    [[nodiscard]] std::size_t capacity() const noexcept {
        return slots_.size();
    }

  private:
    std::vector<T> slots_;
    std::atomic<std::size_t> head_{};
    std::atomic<std::size_t> tail_{};
};

struct MixerVoiceState {
    bool active{};
    bool paused{};
    bool looping{};
    bool started{};
    std::uint32_t generation{};
    std::uint32_t bus{};
    const AudioClip* clip{};
    double position{};
    std::int64_t start_frame{};
    VoiceParameters target{};
    VoiceParameters current{};
    float low_pass_left{};
    float low_pass_right{};
};

class Reverb final {
  public:
    Reverb();
    void configure(const AudioReverb& settings, std::uint32_t sample_rate);
    void reset() noexcept;
    void process(float input, float& left, float& right) noexcept;

  private:
    struct Comb {
        std::vector<float> line;
        std::size_t cursor{};
        float store{};
    };
    struct Allpass {
        std::vector<float> line;
        std::size_t cursor{};
    };

    std::vector<Comb> combs_;
    std::vector<Allpass> allpasses_;
    float feedback_{0.84F};
    float damping_{0.2F};
};

class Mixer final {
  public:
    Mixer(std::uint32_t sample_rate, std::uint32_t voice_budget,
          std::uint32_t bus_capacity, std::uint32_t command_capacity,
          float ramp_seconds);

    [[nodiscard]] bool submit(const MixerCommand& command) noexcept;
    [[nodiscard]] bool take_event(MixerEvent& event) noexcept;

    std::size_t render(std::span<float> interleaved_stereo) noexcept;
    void advance(std::size_t frames) noexcept;

    [[nodiscard]] std::uint32_t sample_rate() const noexcept {
        return sample_rate_;
    }
    [[nodiscard]] std::int64_t clock() const noexcept {
        return clock_.load(std::memory_order_relaxed);
    }
    [[nodiscard]] std::size_t voice_capacity() const noexcept {
        return voices_.size();
    }
    [[nodiscard]] std::size_t active_voices() const noexcept {
        return active_.load(std::memory_order_relaxed);
    }
    [[nodiscard]] std::uint64_t rendered_frames() const noexcept {
        return rendered_.load(std::memory_order_relaxed);
    }

  private:
    void drain_commands() noexcept;
    void apply(const MixerCommand& command) noexcept;
    void release(MixerVoiceState& voice, MixerEventKind kind) noexcept;
    void render_block(std::span<float> block) noexcept;

    std::uint32_t sample_rate_{audio_default_sample_rate};
    float ramp_{0.02F};
    std::vector<MixerVoiceState> voices_;
    std::vector<AudioBusSettings> buses_;
    std::vector<float> bus_scratch_;
    std::vector<float> bus_low_pass_;
    std::vector<float> reverb_scratch_;
    MixerRing<MixerCommand> commands_;
    MixerRing<MixerEvent> events_;
    Reverb reverb_;
    AudioReverb reverb_settings_{};
    float master_gain_{1.0F};
    float master_current_{1.0F};
    bool suspended_{};
    std::atomic<std::int64_t> clock_{};
    std::atomic<std::size_t> active_{};
    std::atomic<std::uint64_t> rendered_{};
};

} // namespace voxel
