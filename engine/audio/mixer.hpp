#pragma once

#include "audio/audio_stream.hpp"

#include <atomic>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_zone.hpp>

namespace voxel {

/**
 * Per-voice target gains, rate, filter, reverb send and spatial flag.
 */
struct VoiceParameters {
    float gain_left{1.0F};
    float gain_right{1.0F};
    float rate{1.0F};
    float low_pass{1.0F};
    float reverb_send{};
    bool spatial{true};
};

/**
 * Kinds of command the control thread sends to the mixer.
 */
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

/**
 * A command for the mixer; which fields apply depends on kind.
 */
struct MixerCommand {
    MixerCommandKind kind{MixerCommandKind::Update};
    std::uint32_t voice{};
    std::uint32_t generation{};
    std::uint32_t bus{};
    const AudioClip* clip{};
    StreamRing* ring{};
    std::uint32_t source_rate{};
    bool looping{};
    bool flag{};
    std::int64_t start_frame{};
    std::int64_t offset{};
    VoiceParameters parameters{};
    AudioBusSettings bus_settings{};
    AudioReverb reverb{};
    float master_gain{1.0F};
};

/**
 * Why a voice stopped: it played out, or it was released.
 */
enum class MixerEventKind : std::uint8_t { Finished, Released };

/**
 * Notice from the mixer that a voice ended, returning its clip and ring.
 */
struct MixerEvent {
    MixerEventKind kind{MixerEventKind::Finished};
    std::uint32_t voice{};
    std::uint32_t generation{};
    const AudioClip* clip{};
    StreamRing* ring{};
    std::int64_t position{};
};

/**
 * Lock-free single-producer single-consumer queue of fixed capacity.
 */
template <class T> class MixerRing final {
  public:
    /**
     * @brief Allocates the queue.
     * @param capacity Slot count; at least 2, and one slot stays unused.
     */
    explicit MixerRing(std::size_t capacity)
        : slots_(capacity < 2 ? 2 : capacity) {}

    /**
     * @brief Appends a value from the producer thread.
     * @param value Value to copy in.
     * @return False when the queue is full.
     */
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

    /**
     * @brief Removes the oldest value from the consumer thread.
     * @param value Receives the value.
     * @return False when the queue is empty.
     */
    [[nodiscard]] bool pop(T& value) noexcept {
        const std::size_t tail = tail_.load(std::memory_order_relaxed);
        if (tail == head_.load(std::memory_order_acquire)) {
            return false;
        }
        value = slots_[tail];
        tail_.store((tail + 1) % slots_.size(), std::memory_order_release);
        return true;
    }

    /**
     * @brief Slot count, including the unused slot.
     * @return The number of slots.
     */
    [[nodiscard]] std::size_t capacity() const noexcept {
        return slots_.size();
    }

  private:
    std::vector<T> slots_;
    std::atomic<std::size_t> head_{};
    std::atomic<std::size_t> tail_{};
};

/**
 * Audio-thread state of one voice: playback position, ramps and filter memory.
 */
struct MixerVoiceState {
    bool active{};
    bool paused{};
    bool looping{};
    bool started{};
    std::uint32_t generation{};
    std::uint32_t bus{};
    const AudioClip* clip{};
    StreamRing* ring{};
    double position{};
    double rate_scale{1.0};
    double stream_fraction{};
    float stream_a_left{};
    float stream_a_right{};
    float stream_b_left{};
    float stream_b_right{};
    std::int64_t start_frame{};
    VoiceParameters target{};
    VoiceParameters current{};
    float low_pass_left{};
    float low_pass_right{};
};

/**
 * Stereo reverb of parallel comb filters feeding series allpass filters.
 */
class Reverb final {
  public:
    /**
     * @brief Creates the comb and allpass stages without delay lines.
     */
    Reverb();
    /**
     * @brief Sizes the delay lines for a sample rate, clearing any line whose
     * length changes.
     * @param sample_rate Output sample rate in Hz.
     */
    void resize(std::uint32_t sample_rate);
    /**
     * @brief Sets feedback from the decay time and the damping.
     * @param settings Reverb decay and damping; send is not used here.
     */
    void configure(const AudioReverb& settings) noexcept;
    /**
     * @brief Clears all delay lines and filter state.
     */
    void reset() noexcept;
    /**
     * @brief Runs one mono input sample through the reverb.
     * @param input Dry send sample.
     * @param out Receives the wet stereo sample.
     */
    void process(float input, StereoSample& out) noexcept;

  private:
    /**
     * One damped feedback comb filter.
     */
    struct Comb {
        std::vector<float> line;
        std::size_t cursor{};
        float store{};
    };
    /**
     * One allpass filter.
     */
    struct Allpass {
        std::vector<float> line;
        std::size_t cursor{};
    };

    std::vector<Comb> combs_;
    std::vector<Allpass> allpasses_;
    float feedback_{0.84F};
    float damping_{0.2F};
};

/**
 * Sizing and ramp settings for a Mixer.
 */
struct MixerConfig {
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t voice_budget{audio_default_voice_budget};
    std::uint32_t bus_capacity{32};
    std::uint32_t command_capacity{1024};
    float ramp_seconds{0.02F};
};

/**
 * The audio-thread mixer: renders voices into buses, reverb and master, driven
 * by a command queue.
 */
class Mixer final {
  public:
    /**
     * @brief Allocates voices, buses, scratch buffers and queues.
     * @param config Sample rate, voice budget, bus capacity, queue capacity and
     * ramp time; zeros select defaults.
     */
    explicit Mixer(const MixerConfig& config);

    /**
     * @brief Queues a command for the next render.
     * @param command Command to queue.
     * @return False when the queue is full.
     */
    [[nodiscard]] bool submit(const MixerCommand& command) noexcept;
    /**
     * @brief Takes the oldest mixer event.
     * @param event Receives the event.
     * @return False when there is none.
     */
    [[nodiscard]] bool take_event(MixerEvent& event) noexcept;

    /**
     * @brief Applies queued commands and renders interleaved stereo audio.
     * @param interleaved_stereo Output buffer, filled completely.
     * @return Frames rendered.
     */
    std::size_t render(std::span<float> interleaved_stereo) noexcept;
    /**
     * @brief Applies queued commands and runs the mixer forward without keeping
     * output.
     * @param frames Frames to run.
     */
    void advance(std::size_t frames) noexcept;

    /**
     * @brief Output sample rate.
     * @return Rate in Hz.
     */
    [[nodiscard]] std::uint32_t sample_rate() const noexcept {
        return sample_rate_;
    }
    /**
     * @brief Frames rendered so far on the mixer clock.
     * @return The clock in frames.
     */
    [[nodiscard]] std::int64_t clock() const noexcept {
        return clock_.load(std::memory_order_relaxed);
    }
    /**
     * @brief Number of voice slots.
     * @return The voice count.
     */
    [[nodiscard]] std::size_t voice_capacity() const noexcept {
        return voices_.size();
    }
    /**
     * @brief Voices that were audible in the last block.
     * @return The voice count.
     */
    [[nodiscard]] std::size_t active_voices() const noexcept {
        return active_.load(std::memory_order_relaxed);
    }
    /**
     * @brief Total frames rendered.
     * @return The frame count.
     */
    [[nodiscard]] std::uint64_t rendered_frames() const noexcept {
        return rendered_.load(std::memory_order_relaxed);
    }

  private:
    /**
     * @brief Applies every queued command.
     */
    void drain_commands() noexcept;
    /**
     * @brief Applies one command to the mixer, ignoring voice commands with a
     * stale generation.
     * @param command Command to apply.
     */
    void apply(const MixerCommand& command) noexcept;
    /**
     * @brief Deactivates a voice and posts an event returning its clip and
     * ring.
     * @param voice Voice to release.
     * @param kind Finished or Released.
     */
    void release(MixerVoiceState& voice, MixerEventKind kind) noexcept;
    /**
     * @brief Mixes one block of active voices through buses, reverb and master
     * gain.
     * @param block Interleaved stereo output for at most one render block.
     */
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
