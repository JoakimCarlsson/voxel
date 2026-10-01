#include "audio/mixer.hpp"

#include "core/profiling.hpp"

#include <algorithm>
#include <array>
#include <cmath>

namespace voxel {
namespace {

constexpr std::size_t render_block_frames = 256;
constexpr std::array<std::size_t, 4> comb_lengths{1557, 1617, 1491, 1422};
constexpr std::array<std::size_t, 2> allpass_lengths{225, 341};

/**
 * Target value and maximum step for approach.
 */
struct Approach {
    float target{};
    float step{};
};

/**
 * @brief Moves a value toward a target by at most one step.
 * @param current Present value.
 * @param to Target and step; a non-positive step jumps to the target.
 * @return The next value.
 */
[[nodiscard]] float approach(float current, const Approach& to) noexcept {
    if (to.step <= 0.0F) {
        return to.target;
    }
    const float delta = to.target - current;
    if (std::fabs(delta) <= to.step) {
        return to.target;
    }
    return current + (delta > 0.0F ? to.step : -to.step);
}

/**
 * @brief Linearly interpolated mono sample at a fractional position, averaging
 * all channels.
 * @param clip Source clip.
 * @param position Fractional frame position.
 * @return The sample.
 */
[[nodiscard]] float clip_frame_mono(const AudioClip& clip,
                                    double position) noexcept {
    const auto index = static_cast<std::int64_t>(position);
    const auto fraction =
        static_cast<float>(position - static_cast<double>(index));
    float first = 0.0F;
    float second = 0.0F;
    for (std::uint32_t channel = 0; channel < clip.channels(); ++channel) {
        first += clip.sample(index, channel);
        second += clip.sample(index + 1, channel);
    }
    const auto scale = 1.0F / static_cast<float>(clip.channels());
    return ((first * (1.0F - fraction)) + (second * fraction)) * scale;
}

/**
 * Fractional frame position and channel within a clip.
 */
struct ClipCursor {
    double position{};
    std::uint32_t channel{};
};

/**
 * @brief Linearly interpolated sample of one channel, clamped to the last
 * channel.
 * @param clip Source clip.
 * @param cursor Fractional position and channel.
 * @return The sample.
 */
[[nodiscard]] float clip_frame_channel(const AudioClip& clip,
                                       const ClipCursor& cursor) noexcept {
    const double position = cursor.position;
    const auto index = static_cast<std::int64_t>(position);
    const auto fraction =
        static_cast<float>(position - static_cast<double>(index));
    const std::uint32_t source =
        cursor.channel < clip.channels() ? cursor.channel : clip.channels() - 1;
    return (clip.sample(index, source) * (1.0F - fraction)) +
           (clip.sample(index + 1, source) * fraction);
}

} // namespace

Reverb::Reverb() {
    combs_.resize(comb_lengths.size());
    allpasses_.resize(allpass_lengths.size());
}

void Reverb::resize(std::uint32_t sample_rate) {
    const float scale = static_cast<float>(sample_rate) / 44100.0F;
    for (std::size_t index = 0; index < combs_.size(); ++index) {
        const auto length = static_cast<std::size_t>(
            static_cast<float>(comb_lengths[index]) * scale);
        if (combs_[index].line.size() != length) {
            combs_[index].line.assign(std::max<std::size_t>(length, 1), 0.0F);
            combs_[index].cursor = 0;
            combs_[index].store = 0.0F;
        }
    }
    for (std::size_t index = 0; index < allpasses_.size(); ++index) {
        const auto length = static_cast<std::size_t>(
            static_cast<float>(allpass_lengths[index]) * scale);
        if (allpasses_[index].line.size() != length) {
            allpasses_[index].line.assign(std::max<std::size_t>(length, 1),
                                          0.0F);
            allpasses_[index].cursor = 0;
        }
    }
}

void Reverb::configure(const AudioReverb& settings) noexcept {
    const float decay = std::clamp(settings.decay_seconds, 0.05F, 12.0F);
    feedback_ = std::clamp(1.0F - (0.45F / decay), 0.1F, 0.96F);
    damping_ = std::clamp(settings.damping, 0.0F, 0.98F);
}

void Reverb::reset() noexcept {
    for (Comb& comb : combs_) {
        std::ranges::fill(comb.line, 0.0F);
        comb.store = 0.0F;
    }
    for (Allpass& allpass : allpasses_) {
        std::ranges::fill(allpass.line, 0.0F);
    }
}

void Reverb::process(float input, StereoSample& out) noexcept {
    float accumulated = 0.0F;
    for (Comb& comb : combs_) {
        if (comb.line.empty()) {
            continue;
        }
        const float sampled = comb.line[comb.cursor];
        comb.store = (sampled * (1.0F - damping_)) + (comb.store * damping_);
        comb.line[comb.cursor] = input + (comb.store * feedback_);
        comb.cursor = (comb.cursor + 1) % comb.line.size();
        accumulated += sampled;
    }
    float value = accumulated * 0.25F;
    for (Allpass& allpass : allpasses_) {
        if (allpass.line.empty()) {
            continue;
        }
        const float sampled = allpass.line[allpass.cursor];
        const float output = sampled - value;
        allpass.line[allpass.cursor] = value + (sampled * 0.5F);
        allpass.cursor = (allpass.cursor + 1) % allpass.line.size();
        value = output;
    }
    out.left = value;
    out.right = -value;
}

Mixer::Mixer(const MixerConfig& config)
    : sample_rate_{config.sample_rate == 0 ? audio_default_sample_rate
                                           : config.sample_rate},
      voices_(config.voice_budget == 0 ? 1 : config.voice_budget),
      buses_(config.bus_capacity == 0 ? 1 : config.bus_capacity),
      bus_scratch_(static_cast<std::size_t>(
                       config.bus_capacity == 0 ? 1 : config.bus_capacity) *
                   2 * render_block_frames),
      bus_low_pass_(static_cast<std::size_t>(
                        config.bus_capacity == 0 ? 1 : config.bus_capacity) *
                    2),
      reverb_scratch_(render_block_frames), commands_{config.command_capacity},
      events_{config.command_capacity} {
    ramp_ =
        config.ramp_seconds <= 0.0F
            ? 0.0F
            : 1.0F / (config.ramp_seconds * static_cast<float>(sample_rate_));
    reverb_.resize(sample_rate_);
    reverb_.configure(reverb_settings_);
}

bool Mixer::submit(const MixerCommand& command) noexcept {
    return commands_.push(command);
}

bool Mixer::take_event(MixerEvent& event) noexcept {
    return events_.pop(event);
}

void Mixer::release(MixerVoiceState& voice, MixerEventKind kind) noexcept {
    if (!voice.active) {
        return;
    }
    MixerEvent event;
    event.kind = kind;
    event.voice = static_cast<std::uint32_t>(&voice - voices_.data());
    event.generation = voice.generation;
    event.clip = voice.clip;
    event.ring = voice.ring;
    event.position = static_cast<std::int64_t>(voice.position);
    static_cast<void>(events_.push(event));
    voice.active = false;
    voice.paused = false;
    voice.started = false;
    voice.clip = nullptr;
    voice.ring = nullptr;
    voice.position = 0.0;
}

void Mixer::apply(const MixerCommand& command) noexcept {
    switch (command.kind) {
    case MixerCommandKind::Master:
        master_gain_ = command.master_gain;
        return;
    case MixerCommandKind::Suspend:
        suspended_ = command.flag;
        return;
    case MixerCommandKind::Reverb:
        reverb_settings_ = command.reverb;
        reverb_.configure(reverb_settings_);
        return;
    case MixerCommandKind::Bus:
        if (command.bus < buses_.size()) {
            buses_[command.bus] = command.bus_settings;
        }
        return;
    case MixerCommandKind::StopAll:
        for (MixerVoiceState& voice : voices_) {
            if (voice.active) {
                release(voice, MixerEventKind::Finished);
            }
        }
        return;
    default:
        break;
    }
    if (command.voice >= voices_.size()) {
        return;
    }
    MixerVoiceState& voice = voices_[command.voice];
    if (command.kind == MixerCommandKind::Start) {
        if (voice.active) {
            release(voice, MixerEventKind::Released);
        }
        voice.active = true;
        voice.paused = false;
        voice.started = false;
        voice.generation = command.generation;
        voice.bus = command.bus;
        voice.clip = command.clip;
        voice.ring = command.ring;
        voice.looping = command.looping;
        voice.position = static_cast<double>(command.offset);
        voice.rate_scale = command.source_rate == 0
                               ? 1.0
                               : static_cast<double>(command.source_rate) /
                                     static_cast<double>(sample_rate_);
        voice.stream_fraction = 2.0;
        voice.stream_a_left = 0.0F;
        voice.stream_a_right = 0.0F;
        voice.stream_b_left = 0.0F;
        voice.stream_b_right = 0.0F;
        voice.start_frame = command.start_frame;
        voice.target = command.parameters;
        voice.current = command.parameters;
        voice.current.gain_left = 0.0F;
        voice.current.gain_right = 0.0F;
        voice.low_pass_left = 0.0F;
        voice.low_pass_right = 0.0F;
        return;
    }
    if (!voice.active || voice.generation != command.generation) {
        return;
    }
    switch (command.kind) {
    case MixerCommandKind::Update:
        voice.target = command.parameters;
        voice.bus = command.bus;
        voice.looping = command.looping;
        break;
    case MixerCommandKind::Pause:
        voice.paused = true;
        break;
    case MixerCommandKind::Resume:
        voice.paused = false;
        break;
    case MixerCommandKind::Stop:
        release(voice, MixerEventKind::Released);
        break;
    default:
        break;
    }
}

void Mixer::drain_commands() noexcept {
    MixerCommand command;
    while (commands_.pop(command)) {
        apply(command);
    }
}

void Mixer::render_block(std::span<float> block) noexcept {
    VOXEL_PROFILE_ZONE("mix");
    const std::size_t frames = block.size() / audio_channel_count;
    std::ranges::fill(block, 0.0F);
    const std::size_t bus_count = buses_.size();
    std::span<float> scratch{bus_scratch_.data(),
                             bus_count * audio_channel_count * frames};
    std::ranges::fill(scratch, 0.0F);
    std::vector<float>& sends = bus_low_pass_;
    const std::int64_t clock = clock_.load(std::memory_order_relaxed);
    std::size_t audible = 0;

    const std::span<float> reverb_input{reverb_scratch_.data(), frames};
    std::ranges::fill(reverb_input, 0.0F);

    for (MixerVoiceState& voice : voices_) {
        if (!voice.active || (voice.clip == nullptr && voice.ring == nullptr)) {
            continue;
        }
        const AudioClip* clip = voice.clip;
        const std::size_t bus =
            voice.bus < bus_count ? voice.bus : bus_count - 1;
        const AudioBusSettings& settings = buses_[bus];
        const double rate =
            static_cast<double>(std::max(voice.target.rate, 0.001F)) *
            (clip != nullptr ? static_cast<double>(clip->sample_rate()) /
                                   static_cast<double>(sample_rate_)
                             : voice.rate_scale);
        const bool stereo_source =
            !voice.target.spatial &&
            (clip != nullptr ? clip->channels() > 1
                             : voice.ring->channels() > 1);
        bool finished = false;
        for (std::size_t frame = 0; frame < frames && !finished; ++frame) {
            const std::int64_t now = clock + static_cast<std::int64_t>(frame);
            if (!voice.started) {
                if (now < voice.start_frame) {
                    continue;
                }
                voice.started = true;
            }
            if (voice.paused || suspended_) {
                continue;
            }
            if (clip != nullptr &&
                voice.position >= static_cast<double>(clip->frames().value)) {
                if (!voice.looping || clip->frames().value <= 0) {
                    finished = true;
                    break;
                }
                voice.position = std::fmod(
                    voice.position, static_cast<double>(clip->frames().value));
            }
            voice.current.gain_left =
                approach(voice.current.gain_left,
                         Approach{voice.target.gain_left, ramp_});
            voice.current.gain_right =
                approach(voice.current.gain_right,
                         Approach{voice.target.gain_right, ramp_});
            voice.current.low_pass = approach(
                voice.current.low_pass, Approach{voice.target.low_pass, ramp_});
            voice.current.reverb_send =
                approach(voice.current.reverb_send,
                         Approach{voice.target.reverb_send, ramp_});

            float left = 0.0F;
            float right = 0.0F;
            if (clip == nullptr) {
                while (voice.stream_fraction >= 1.0) {
                    voice.stream_fraction -= 1.0;
                    voice.stream_a_left = voice.stream_b_left;
                    voice.stream_a_right = voice.stream_b_right;
                    StereoSample next{};
                    if (!voice.ring->read_frame(next)) {
                        if (voice.ring->exhausted()) {
                            finished = true;
                            break;
                        }
                        voice.ring->count_underrun();
                        next = StereoSample{};
                    }
                    voice.stream_b_left = next.left;
                    voice.stream_b_right = next.right;
                    voice.position += 1.0;
                }
                if (finished) {
                    break;
                }
                const auto blend = static_cast<float>(voice.stream_fraction);
                left = voice.stream_a_left +
                       ((voice.stream_b_left - voice.stream_a_left) * blend);
                right = voice.stream_a_right +
                        ((voice.stream_b_right - voice.stream_a_right) * blend);
                if (!stereo_source) {
                    const float mono = (left + right) * 0.5F;
                    left = mono;
                    right = mono;
                }
            } else if (stereo_source) {
                left = clip_frame_channel(*clip, ClipCursor{voice.position, 0});
                right =
                    clip_frame_channel(*clip, ClipCursor{voice.position, 1});
            } else {
                const float mono = clip_frame_mono(*clip, voice.position);
                left = mono;
                right = mono;
            }
            const float cutoff =
                std::clamp(voice.current.low_pass, 0.02F, 1.0F);
            voice.low_pass_left += (left - voice.low_pass_left) * cutoff;
            voice.low_pass_right += (right - voice.low_pass_right) * cutoff;
            left = voice.low_pass_left * voice.current.gain_left;
            right = voice.low_pass_right * voice.current.gain_right;

            const std::size_t offset =
                ((bus * frames) + frame) * audio_channel_count;
            scratch[offset] += left;
            scratch[offset + 1] += right;
            reverb_input[frame] +=
                (left + right) * 0.5F *
                std::clamp(voice.current.reverb_send + settings.reverb_send,
                           0.0F, 1.0F);
            if (clip == nullptr) {
                voice.stream_fraction += rate;
            } else {
                voice.position += rate;
            }
        }
        if (finished) {
            release(voice, MixerEventKind::Finished);
            continue;
        }
        ++audible;
    }

    for (std::size_t bus = 0; bus < bus_count; ++bus) {
        const AudioBusSettings& settings = buses_[bus];
        const float gain =
            settings.muted ? 0.0F : std::max(settings.gain, 0.0F);
        const float cutoff = std::clamp(settings.low_pass, 0.02F, 1.0F);
        float& state_left = sends[bus * 2];
        float& state_right = sends[(bus * 2) + 1];
        for (std::size_t frame = 0; frame < frames; ++frame) {
            const std::size_t offset =
                ((bus * frames) + frame) * audio_channel_count;
            state_left += (scratch[offset] - state_left) * cutoff;
            state_right += (scratch[offset + 1] - state_right) * cutoff;
            block[frame * audio_channel_count] += state_left * gain;
            block[(frame * audio_channel_count) + 1] += state_right * gain;
        }
    }

    for (std::size_t frame = 0; frame < frames; ++frame) {
        master_current_ =
            approach(master_current_, Approach{master_gain_, ramp_});
        StereoSample wet{};
        reverb_.process(reverb_input[frame] * reverb_settings_.send, wet);
        const std::size_t offset = frame * audio_channel_count;
        block[offset] = (block[offset] + wet.left) * master_current_;
        block[offset + 1] = (block[offset + 1] + wet.right) * master_current_;
    }

    clock_.store(clock + static_cast<std::int64_t>(frames),
                 std::memory_order_relaxed);
    active_.store(audible, std::memory_order_relaxed);
    rendered_.fetch_add(static_cast<std::uint64_t>(frames),
                        std::memory_order_relaxed);
}

std::size_t Mixer::render(std::span<float> interleaved_stereo) noexcept {
    drain_commands();
    const std::size_t total = interleaved_stereo.size() / audio_channel_count;
    std::size_t done = 0;
    while (done < total) {
        const std::size_t count = std::min(render_block_frames, total - done);
        render_block(interleaved_stereo.subspan(done * audio_channel_count,
                                                count * audio_channel_count));
        done += count;
    }
    return done;
}

void Mixer::advance(std::size_t frames) noexcept {
    drain_commands();
    std::array<float, render_block_frames * audio_channel_count> discard{};
    std::size_t done = 0;
    while (done < frames) {
        const std::size_t count = std::min(render_block_frames, frames - done);
        render_block(
            std::span<float>{discard.data(), count * audio_channel_count});
        done += count;
    }
}

} // namespace voxel
